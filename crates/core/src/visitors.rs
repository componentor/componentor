//! What visitors see: only what is published, at one address each.
//!
//! - A page is at `/its-slug`, under its parents: `/about/history`.
//! - An entry of every other type is at `/type/its-slug`, such as `/post/our-bread`.
//! - In the site's other languages, the language's own part comes first: `/no/kontakt`. The main language
//!   has none, so a site with one language never shows it.
//!
//! Anything else, and everything that isn't published, isn't there. Nothing here says which of the two it is.

use std::collections::BTreeSet;

use serde_json::{Map, Value as Json};

use crate::content::fields::{CONTENT, MAIN_PICTURE};
use crate::content::media::{CopyKind, PictureCopy};
use crate::content::{Language, Picture, Post, PostStatus, PostType, language, media, post_type};
use crate::files::{FileKey, FilePath};
use crate::page::{Page, Pictures, Placed};
use crate::ports::Storage;
use crate::query::{Cursor, Filter, MAX_LIMIT, Query, Target};
use crate::record::{Kind, Scalar};
use crate::{Error, Id, LanguageTag, Result, Timestamp};

/// The first parts of addresses that the program itself uses. Its files have a dot in their names, which no slug
/// has.
const OWN: [&str; 9] = [
    "api",
    "dashboard",
    "dev",
    "fonts",
    "mcp",
    "media",
    "oauth",
    "site",
    "up",
];

/// Those who show a link want at least 1,200 pixels, and refuse files that are large.
const WIDEST_SHARED: u32 = 1280;
/// How deep pages can be under each other and still have an address.
const DEEPEST: usize = 20;

/// The first parts of addresses that a page can't have, because something else is there.
pub(crate) async fn reserved<S: Storage>(storage: &S) -> Result<BTreeSet<String>> {
    let mut names: BTreeSet<String> = OWN.iter().map(|name| (*name).to_owned()).collect();
    names.extend(post_type::list(storage).await?.into_iter().map(|ty| ty.name));
    names.extend(language::list(storage).await?.into_iter().map(|language| language.path));
    Ok(names)
}

/// A copy of a picture: what it is, and where its file is. `key` is the random part of its address. The original has
/// no address, and neither have pictures in the trash and files that were replaced.
///
/// # Errors
///
/// Returns [`Error::NotFound`] when there's no such copy, and an error when storage fails.
pub async fn picture<S: Storage>(storage: &S, key: &str, name: &str) -> Result<(PictureCopy, FilePath)> {
    let key = FileKey::parse(key).ok_or(Error::NotFound)?;
    let query = Query::new(Kind::Media)
        .column_eq("file_key", Scalar::Text(key.as_str().into()))
        .filter(Filter::IsNull(Target::Column("trashed_at".into())))
        .limit(1);
    let found = storage.query(&query).await?.records.pop().ok_or(Error::NotFound)?;
    let picture = Picture::from_record(&found)?;
    let copy = picture.file.copy(name).ok_or(Error::NotFound)?;
    Ok((copy.clone(), picture.file.key.file(&copy.name)?))
}

/// The main picture of an entry with these field values. A field of another type can have the same name, from before
/// there were main pictures.
#[must_use]
pub fn main_picture(fields: &Map<String, Json>) -> Option<Placed<'_>> {
    fields.get(MAIN_PICTURE)?.as_object().and_then(Placed::read)
}

/// The picture that others show with a link to an entry: the address of a copy on the site, its width and height, and
/// what it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shared<'a> {
    /// Such as `/media/9fK2/1280.webp`.
    pub address: String,
    /// In pixels.
    pub width: u32,
    /// In pixels.
    pub height: u32,
    /// What it shows, if someone said so.
    pub description: &'a str,
}

/// A published entry, as visitors get it.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    /// The entry.
    pub post: Post,
    /// Its content.
    pub page: Page,
    /// Its one address on the site, such as `/about/history`. Not encoded.
    pub address: String,
    /// The pictures that it shows, as they are now.
    pub pictures: Pictures,
}

impl Shown {
    /// The main picture, if it has one.
    #[must_use]
    pub fn main_picture(&self) -> Option<Placed<'_>> {
        main_picture(&self.post.fields)
    }

    /// What is shown with a link to it elsewhere: the main picture. Nobody shows drawings or moving pictures there, so
    /// it's always one that stands still, or none.
    #[must_use]
    pub fn shared(&self) -> Option<Shared<'_>> {
        let placed = self.main_picture()?;
        let file = self.pictures.file(placed.id)?;
        let still = |copy: &&PictureCopy| matches!(copy.kind, CopyKind::Still | CopyKind::FirstFrame);
        let copies = || file.copies.iter().filter(still);
        let copy = copies()
            .rfind(|copy| copy.width <= WIDEST_SHARED)
            .or_else(|| copies().next())?;
        Some(Shared {
            address: file.address(copy),
            width: copy.width,
            height: copy.height,
            description: placed.description,
        })
    }

    /// The start of its text, for search engines and lists. Whole words, at most about 160 characters.
    #[must_use]
    pub fn description(&self) -> String {
        start_of(&self.page.to_plain_text(), 160)
    }
}

/// What is at an address.
#[derive(Debug, Clone, PartialEq)]
pub enum At {
    /// The front page of the site in a language.
    Front(LanguageTag),
    /// An entry.
    Entry(Box<Shown>),
}

/// Some of the newest posts.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Newest {
    /// The posts, newest first.
    pub posts: Vec<Shown>,
    /// Where the older ones start, if there are any.
    pub older: Option<String>,
}

/// What visitors can see on a site.
#[derive(Debug)]
pub struct Visitors<'a, S> {
    storage: &'a S,
    main: LanguageTag,
    /// The languages that visitors can see.
    languages: Vec<Language>,
    types: Vec<PostType>,
}

impl<'a, S: Storage> Visitors<'a, S> {
    /// Look at the site as a visitor. `None` when it has no language yet, before it's set up.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn new(storage: &'a S) -> Result<Option<Self>> {
        let languages = language::list(storage).await?;
        if languages.is_empty() {
            return Ok(None);
        }
        Ok(Some(Self {
            storage,
            main: language::main(storage).await?,
            languages: languages.into_iter().filter(|language| language.visible).collect(),
            types: post_type::list(storage).await?,
        }))
    }

    /// The site's main language.
    #[must_use]
    pub const fn main(&self) -> &LanguageTag {
        &self.main
    }

    /// The address of the front page in a language, if visitors can see it.
    #[must_use]
    pub fn front(&self, tag: &LanguageTag) -> Option<String> {
        if *tag == self.main {
            return Some("/".into());
        }
        let language = self.languages.iter().find(|language| language.tag == *tag)?;
        Some(format!("/{}", language.path))
    }

    /// The address an entry has when it's published. `None` when it can't have one: its type or language isn't
    /// for visitors, or it or a page above it has no slug.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn address(&self, post: &Post) -> Result<Option<String>> {
        self.address_of(&post.post_type, &post.language, &post.slug, post.parent_id)
            .await
    }

    async fn address_of(
        &self,
        post_type: &str,
        tag: &LanguageTag,
        slug: &str,
        parent: Option<Id>,
    ) -> Result<Option<String>> {
        let Some(ty) = self.types.iter().find(|ty| ty.name == post_type && !ty.hidden) else {
            return Ok(None);
        };
        let Some(front) = self.front(tag) else {
            return Ok(None);
        };
        let mut parts = vec![slug.to_owned()];
        let mut parent = parent.filter(|_| ty.hierarchical);
        while let Some(id) = parent {
            if parts.len() >= DEEPEST {
                return Ok(None);
            }
            let query = Query::new(Kind::Post).column_eq("id", Scalar::Id(id)).limit(1);
            let above = self.storage.rows(&query, &["slug", "parent_id"]).await?;
            let Some(above) = above.first() else {
                return Ok(None);
            };
            parts.push(above.text("slug").unwrap_or_default().to_owned());
            parent = above.id_in("parent_id");
        }
        if parts.iter().any(String::is_empty) {
            return Ok(None);
        }
        if ty.name != "page" {
            parts.push(ty.name.clone());
        }
        parts.reverse();
        Ok(Some(format!("{}/{}", front.trim_end_matches('/'), parts.join("/"))))
    }

    /// What is at an address, given as its parts: `/about/history` is `["about", "history"]`, decoded.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] when visitors can see nothing there.
    pub async fn at(&self, parts: &[String]) -> Result<At> {
        let other = parts.first().and_then(|first| {
            let mut others = self.languages.iter().filter(|language| language.tag != self.main);
            others.find(|language| language.path == *first)
        });
        let (tag, rest) = other.map_or((&self.main, parts), |language| (&language.tag, &parts[1..]));
        let Some(slug) = rest.last() else {
            return Ok(At::Front(tag.clone()));
        };
        // The columns of a slug and a type are this long. PostgreSQL can't even ask for some control characters.
        let can_be =
            |part: &String| !part.is_empty() && part.chars().count() <= 200 && !part.contains(char::is_control);
        if rest.len() > DEEPEST + 1 || !rest.iter().all(can_be) {
            return Err(Error::NotFound);
        }
        let ty = match rest {
            [first, _, ..] if self.types.iter().any(|ty| ty.name == *first) => first.as_str(),
            _ => "page",
        };
        // A database may see `Café` and `cafe` as the same, and pages with one slug can be under different
        // parents. So the whole address decides.
        let wanted = format!("/{}", parts.join("/"));
        let query = published(ty, tag).column_eq("slug", Scalar::Text(slug.clone()));
        for record in crate::content::all(self.storage, query).await? {
            let post = Post::from_record(&record)?;
            if self.address(&post).await?.as_deref() == Some(&wanted) {
                let mut shown = shown(post, wanted)?;
                let main = main_picture(&shown.post.fields).map(|placed| placed.id);
                let used: Vec<_> = shown.page.pictures().map(|placed| placed.id).chain(main).collect();
                shown.pictures = media::with_ids(self.storage, used).await?;
                return Ok(At::Entry(Box::new(shown)));
            }
        }
        Err(Error::NotFound)
    }

    /// The newest posts in a language, after `after` from [`Newest::older`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] when `after` isn't a place in the list.
    pub async fn newest(&self, tag: &LanguageTag, after: Option<&str>, limit: u32) -> Result<Newest> {
        let mut query = published("post", tag)
            .filter(Filter::IsNotNull(Target::Column("published_at".into())))
            .order_by("published_at", true)
            .limit(limit);
        if let Some(after) = after {
            let place = after.split_once('.').and_then(|(millis, id)| {
                let at = Timestamp::from_unix_millis(millis.parse().ok()?);
                Some(Cursor(vec![Scalar::Timestamp(at), Scalar::Id(id.parse::<Id>().ok()?)]))
            });
            query = query.after(place.ok_or(Error::NotFound)?);
        }
        let page = self.storage.query(&query).await?;
        let more = page.next.is_some();
        let mut newest = Newest::default();
        for record in &page.records {
            let post = Post::from_record(record)?;
            if more && let Some(at) = post.published_at {
                newest.older = Some(format!("{}.{}", at.unix_millis(), post.id));
            }
            if let Some(address) = self.address(&post).await? {
                newest.posts.push(shown(post, address)?);
            }
        }
        // In a list, only the main pictures are shown.
        let used = newest.posts.iter().filter_map(|shown| Some(shown.main_picture()?.id));
        let pictures = media::with_ids(self.storage, used).await?;
        for shown in &mut newest.posts {
            shown.pictures = pictures.clone();
        }
        Ok(newest)
    }

    /// The published pages that are under no other, for the site's menu: title and address, in their order.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn menu(&self, tag: &LanguageTag, limit: u32) -> Result<Vec<(String, String)>> {
        let query = published("page", tag)
            .filter(Filter::IsNull(Target::Column("parent_id".into())))
            .order_by("menu_order", false)
            .limit(limit);
        let mut pages = Vec::new();
        for page in self.storage.rows(&query, &["title", "slug"]).await? {
            let text = |column| page.text(column).unwrap_or_default();
            if let Some(address) = self.address_of("page", tag, text("slug"), None).await? {
                pages.push((text("title").to_owned(), address));
            }
        }
        Ok(pages)
    }

    /// The other languages that an entry is published in, with its address there.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn versions(&self, post: &Post) -> Result<Vec<(LanguageTag, String)>> {
        let mut found = Vec::new();
        // One for each language at most.
        let query = Query::new(Kind::Post)
            .column_eq("translation_group", Scalar::Id(post.translation_group))
            .column_eq("status", Scalar::Text(PostStatus::Publish.as_str().into()))
            .limit(MAX_LIMIT);
        let columns = ["type", "language", "slug", "parent_id"];
        for other in self.storage.rows(&query, &columns).await? {
            if other.id == post.id {
                continue;
            }
            let text = |column| other.text(column).unwrap_or_default();
            let tag: LanguageTag = text("language").parse()?;
            let address = self.address_of(text("type"), &tag, text("slug"), other.id_in("parent_id"));
            if let Some(address) = address.await? {
                found.push((tag, address));
            }
        }
        Ok(found)
    }
}

fn published(post_type: &str, tag: &LanguageTag) -> Query {
    Query::new(Kind::Post)
        .column_eq("type", Scalar::Text(post_type.to_owned()))
        .column_eq("status", Scalar::Text(PostStatus::Publish.as_str().into()))
        .column_eq("language", Scalar::Text(tag.as_str().to_owned()))
}

fn shown(post: Post, address: String) -> Result<Shown> {
    let page = match post.fields.get(CONTENT) {
        Some(page) => Page::from_json(page)?,
        None => Page::default(),
    };
    Ok(Shown {
        post,
        page,
        address,
        pictures: Pictures::default(),
    })
}

/// The first words of a text, on one line.
fn start_of(text: &str, most: usize) -> String {
    let mut start = String::new();
    let mut count = 0;
    for word in text.split_whitespace() {
        let longer = count + word.chars().count() + usize::from(count > 0);
        if longer > most {
            if start.is_empty() {
                start = word.chars().take(most).collect();
            }
            start.push('…');
            break;
        }
        if count > 0 {
            start.push(' ');
        }
        start.push_str(word);
        count = longer;
    }
    start
}

#[cfg(test)]
mod tests {
    use super::start_of;

    #[test]
    fn a_description_ends_after_a_whole_word() {
        for (text, start) in [
            ("", ""),
            ("One\n\ntwo  three", "One two three"),
            ("One two three four", "One two three…"),
            ("Donaudampfschifffahrt", "Donaudampfsch…"),
        ] {
            assert_eq!(start_of(text, 13), start);
        }
    }
}
