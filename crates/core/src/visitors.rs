//! What visitors see: only what is published, at one address each.
//!
//! - A page is at `/its-slug`, under its parents: `/about/history`.
//! - An entry of every other type is at `/type/its-slug`, such as `/post/our-bread`.
//! - The front page is at `/`. It shows the newest posts, or a page that somebody chose (record 0017). That page has no
//!   other address, and the newest posts are at `/post` then.
//! - In the site's other languages, the language's own part comes first: `/no/kontakt`. The main language
//!   has none, so a site with one language never shows it.
//!
//! Anything else, and everything that isn't published, isn't there. Nothing here says which of the two it is.

mod called;
mod fields;
mod given;
mod listed;
mod menus;
mod parts;

pub use called::called;
pub use fields::made_up;
pub use given::{Wanted, Wording, is_place};
pub use listed::{Listed, Listing};
pub use menus::{Link, Target as LinkTarget, Trees};
pub use parts::{NOBODYS, Parts};

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value as Json};

use crate::content::fields::{CONTENT, MAIN_PICTURE, SEARCH_DESCRIPTION, SEARCH_HIDDEN, SEARCH_PICTURE, SEARCH_TITLE};
use crate::content::media::{CopyKind, PictureCopy};
use crate::content::template::{self, On};
use crate::content::{
    self, FrontPage, Language, Picture, Post, PostStatus, PostType, SearchSettings, icon_set, language, media,
    post_type,
};
use crate::design::Design;
use crate::files::{FileKey, FilePath};
use crate::page::{Elements, Icons, Page, Pictures, Placed};
use crate::ports::Storage;
use crate::query::{Filter, MAX_LIMIT, Query, Target};
use crate::record::{Kind, Scalar};
use crate::{Error, Id, LanguageTag, Result, Row, Timestamp};

/// The first parts of addresses that the program itself uses. Its files have a dot in their names, which no slug
/// has.
const OWN: [&str; 10] = [
    "api",
    "dashboard",
    "dev",
    "fonts",
    "mcp",
    "media",
    "oauth",
    "p",
    "site",
    "up",
];

/// Those who show a link want at least 1,200 pixels, and refuse files that are large.
const WIDEST_SHARED: u32 = 1280;
/// The address of the newest posts when the front page is a page. Each post is under it, and no page can be there, because
/// it's the name of a type.
const POSTS: &str = "post";
/// About as many characters as search engines show of a description.
const SUMMARY: usize = 160;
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
    picture_in(fields, MAIN_PICTURE)
}

fn picture_in<'a>(fields: &'a Map<String, Json>, name: &str) -> Option<Placed<'a>> {
    fields.get(name)?.as_object().and_then(Placed::read)
}

/// The picture that others show with a link to an entry with these field values: its own for that, or the main one.
fn shared_picture(fields: &Map<String, Json>) -> Option<Placed<'_>> {
    picture_in(fields, SEARCH_PICTURE).or_else(|| main_picture(fields))
}

/// The main picture, when it's also at the top of the entry's own page. A picture that somebody chose where a page is built
/// is only there for sharing.
#[must_use]
pub fn top_picture(fields: &Map<String, Json>) -> Option<Placed<'_>> {
    let is_only_shared = fields.get(MAIN_PICTURE)?.get("only_shared") == Some(&Json::Bool(true));
    main_picture(fields).filter(|_| !is_only_shared)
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
    /// The entry. One without a title has the first heading of its page here, as [`called`] says.
    pub post: Post,
    /// Whether somebody gave it a title.
    pub has_own_title: bool,
    /// Its content.
    pub page: Page,
    /// Its one address on the site, such as `/about/history`. Not encoded.
    pub address: String,
    /// The pictures that it shows, as they are now.
    pub pictures: Pictures,
    /// The icons of the site's own that its page shows, as they are now.
    pub icons: Icons,
    /// When what visitors see of it last changed.
    pub changed: Timestamp,
}

/// A page that others are under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Above {
    /// The title.
    pub title: String,
    /// The address. Not encoded.
    pub address: String,
}

impl Shown {
    /// The main picture, if it has one.
    #[must_use]
    pub fn main_picture(&self) -> Option<Placed<'_>> {
        main_picture(&self.post.fields)
    }

    /// What is shown with a link to it elsewhere: the picture that somebody chose for that, or the main picture. Nobody shows
    /// drawings or moving pictures there, so it's always one that stands still, or none.
    #[must_use]
    pub fn shared(&self) -> Option<Shared<'_>> {
        let placed = shared_picture(&self.post.fields)?;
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
        description_of(&self.page)
    }

    /// The title that somebody chose for search engines and shared links, if they did.
    #[must_use]
    pub fn title_for_search(&self) -> Option<&str> {
        said(&self.post.fields, SEARCH_TITLE)
    }

    /// What search engines and shared links say about it: what somebody wrote for that, or else the start of its text.
    #[must_use]
    pub fn summary(&self) -> String {
        self.said_for_search().unwrap_or_else(|| self.description())
    }

    /// What somebody wrote about it for that, if they did.
    #[must_use]
    pub fn said_for_search(&self) -> Option<String> {
        said(&self.post.fields, SEARCH_DESCRIPTION).map(one_line)
    }

    /// Whether search engines are asked to leave it out.
    #[must_use]
    pub fn is_hidden(&self) -> bool {
        self.post.fields.get(SEARCH_HIDDEN) == Some(&Json::Bool(true))
    }
}

/// What somebody wrote in a field. One of the site's own can have the same name, and hold something else.
fn said<'a>(fields: &'a Map<String, Json>, name: &str) -> Option<&'a str> {
    let text = fields.get(name)?.as_str()?.trim();
    (!text.is_empty()).then_some(text)
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What is at an address.
#[derive(Debug, Clone, PartialEq)]
pub enum At {
    /// The newest posts in a language, at [`Visitors::posts`].
    Newest(LanguageTag),
    /// An entry, also when it's the front page.
    Entry(Box<Shown>),
    /// What was here is at this address now.
    Moved(String),
}

/// An entry in another language, when it's published there too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtherVersion {
    /// The language.
    pub language: LanguageTag,
    /// Its address there. Not encoded.
    pub address: String,
    /// Whether search engines are asked to leave that one out.
    pub is_hidden: bool,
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
    /// What somebody chose for the front page, and the published version of it in each language.
    chosen: FrontPage,
    fronts: BTreeMap<LanguageTag, Id>,
    /// Where each of those was before, with where it is now. Links that somebody wrote then still say that.
    before: BTreeMap<String, String>,
    /// The design of the site, and its elements, as they were when this began. All of an answer is made with them.
    design: Design,
    elements: Elements,
    search: SearchSettings,
}

/// What the address of an entry is made of.
struct Spot {
    id: Id,
    post_type: String,
    language: LanguageTag,
    slug: String,
    parent: Option<Id>,
}

impl Spot {
    /// From a row with `type`, `slug` and `parent_id`.
    fn of(row: &Row, language: LanguageTag) -> Self {
        let text = |column| row.text(column).unwrap_or_default().to_owned();
        Self {
            id: row.id,
            post_type: text("type"),
            language,
            slug: text("slug"),
            parent: row.id_in("parent_id"),
        }
    }
}

impl From<&Post> for Spot {
    fn from(post: &Post) -> Self {
        Self {
            id: post.id,
            post_type: post.post_type.clone(),
            language: post.language.clone(),
            slug: post.slug.clone(),
            parent: post.parent_id,
        }
    }
}

impl<'a, S: Storage> Visitors<'a, S> {
    /// Look at the site as a visitor, with the elements that it has now. `None` when it has no language yet, before it's set up.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn new(storage: &'a S, elements: Elements) -> Result<Option<Self>> {
        let languages = language::list(storage).await?;
        if languages.is_empty() {
            return Ok(None);
        }
        let (main, design, chosen, search) = content::design::with_all(storage).await?;
        let mut fronts = BTreeMap::new();
        let mut spots = Vec::new();
        if let Some(group) = chosen.page() {
            for row in storage
                .rows(&published_in(group), &["type", "language", "slug", "parent_id"])
                .await?
            {
                if row.text("type") == Some("page") {
                    let language: LanguageTag = row.text("language").unwrap_or_default().parse()?;
                    fronts.insert(language.clone(), row.id);
                    spots.push(Spot::of(&row, language));
                }
            }
        }
        let mut visitors = Self {
            storage,
            main,
            design,
            elements,
            chosen,
            fronts,
            before: BTreeMap::new(),
            search,
            languages: languages.into_iter().filter(|language| language.visible).collect(),
            types: post_type::list(storage).await?,
        };
        let fronts: Vec<_> = spots.iter().map(|spot| visitors.front(&spot.language)).collect();
        let own = visitors.own_addresses(spots).await?;
        visitors.before = own
            .into_iter()
            .zip(fronts)
            .filter_map(|(own, front)| own.zip(front))
            .collect();
        Ok(Some(visitors))
    }

    /// Where the site is stored.
    #[must_use]
    pub const fn storage(&self) -> &S {
        self.storage
    }

    /// The site's main language.
    #[must_use]
    pub const fn main(&self) -> &LanguageTag {
        &self.main
    }

    /// The design of the site.
    #[must_use]
    pub const fn design(&self) -> &Design {
        &self.design
    }

    /// What the site says to search engines.
    #[must_use]
    pub const fn search(&self) -> &SearchSettings {
        &self.search
    }

    /// The elements that its pages are made of.
    #[must_use]
    pub const fn elements(&self) -> &Elements {
        &self.elements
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

    /// The front pages in the languages that visitors can see, beside `tag`: the language, what it's called, and the address.
    pub fn fronts(&self, tag: &LanguageTag) -> impl Iterator<Item = (&LanguageTag, &str, String)> {
        let others = self.languages.iter().filter(move |language| language.tag != *tag);
        others.filter_map(|language| Some((&language.tag, language.name.as_str(), self.front(&language.tag)?)))
    }

    /// What a language is called, if visitors can see it.
    #[must_use]
    pub fn name_of(&self, tag: &LanguageTag) -> Option<&str> {
        let language = self.languages.iter().find(|language| language.tag == *tag)?;
        Some(&language.name)
    }

    /// Something that visitors can see now and that a template with these fields is around, to show the template with.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn example(&self, tag: &LanguageTag, fields: &Map<String, Json>) -> Result<Option<Shown>> {
        let rules = template::Rule::all(fields);
        let there = || rules.iter().filter(|rule| rule.is_there).map(|rule| &rule.on);
        let one = there().find_map(|on| match on {
            On::Entry(group) => Some(*group),
            _ => None,
        });
        let types: Vec<&str> = there()
            .filter_map(|on| match on {
                On::Type(ty) => Some(ty.as_str()),
                _ => None,
            })
            .collect();
        let mut queries = Vec::new();
        if let Some(group) = one {
            queries.push(
                Query::new(Kind::Post)
                    .column_eq("translation_group", Scalar::Id(group))
                    .column_eq("status", Scalar::Text(PostStatus::Publish.as_str().into())),
            );
        }
        let usual: &[&str] = &["post", "page"];
        let types = if types.is_empty() && one.is_none() {
            usual
        } else {
            &types
        };
        queries.extend(types.iter().map(|ty| {
            let dated = Filter::IsNotNull(Target::Column("published_at".into()));
            published(ty, tag).filter(dated).order_by("published_at", true)
        }));
        for query in queries {
            // Some of them can be what the rules leave out, or without an address.
            for record in self.storage.query(&query.limit(10)).await?.records {
                let post = Post::from_record(&record)?;
                let spot = self.spot(&post);
                if !template::is_on(fields, &spot, tag) {
                    continue;
                }
                if let Some(address) = self.address(&post).await? {
                    return Ok(Some(self.filled((post, record.updated_at), address).await?));
                }
            }
        }
        Ok(None)
    }

    /// The address of the newest posts in a language, if visitors can see it: the front page, unless that is a page.
    #[must_use]
    pub fn posts(&self, tag: &LanguageTag) -> Option<String> {
        let front = self.front(tag)?;
        Some(if self.fronts.contains_key(tag) {
            format!("{}/{POSTS}", front.trim_end_matches('/'))
        } else {
            front
        })
    }

    /// The languages that visitors can see.
    #[must_use]
    pub fn languages(&self) -> &[Language] {
        &self.languages
    }

    /// What somebody chose for the front page.
    #[must_use]
    pub const fn front_choice(&self) -> FrontPage {
        self.chosen
    }

    /// The page that is the front page in a language now. `None` when that is the newest posts.
    #[must_use]
    pub fn front_page(&self, tag: &LanguageTag) -> Option<Id> {
        self.fronts.get(tag).copied()
    }

    /// Whether an entry is a version of the page that was chosen, also when it isn't published.
    #[must_use]
    pub fn is_chosen(&self, post: &Post) -> bool {
        self.chosen.page() == Some(post.translation_group)
    }

    /// Whether an entry is the front page in its language now.
    #[must_use]
    pub fn is_front(&self, post: &Post) -> bool {
        self.front_page(&post.language) == Some(post.id)
    }

    /// The page to offer as the front page: the first one that is published, while nobody has chosen anything. Its id, its
    /// translation group and its title.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn to_offer(&self) -> Result<Option<(Id, Id, String)>> {
        if self.chosen != FrontPage::Unchosen {
            return Ok(None);
        }
        // One page has at most as many versions as there are languages. So with one more, there are two pages.
        let most = u32::try_from(self.languages.len()).unwrap_or(MAX_LIMIT - 1) + 1;
        let query = Query::new(Kind::Post)
            .column_eq("type", Scalar::Text("page".into()))
            .column_eq("status", Scalar::Text(PostStatus::Publish.as_str().into()))
            .limit(most.min(MAX_LIMIT));
        let columns = ["title", "language", "translation_group"];
        let rows = self.storage.rows(&query, &columns).await?;
        let group = |row: &Row| row.id_in("translation_group");
        let first = rows
            .iter()
            .find(|row| row.text("language") == Some(self.main.as_str()))
            .or(rows.first());
        let is_only = rows.iter().all(|row| group(row) == group(&rows[0]));
        Ok(first.filter(|_| is_only).and_then(|row| {
            let title = row.text("title").unwrap_or_default().to_owned();
            Some((row.id, group(row)?, title))
        }))
    }

    /// The address an entry has when it's published. `None` when it can't have one: its type or language isn't
    /// for visitors, or it or a page above it has no slug.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn address(&self, post: &Post) -> Result<Option<String>> {
        let found = self.addresses(vec![Spot::from(post)]).await?;
        Ok(found.into_iter().next().flatten())
    }

    /// The address that an entry would have if it weren't the front page. The pages under it have theirs under this one.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn own_address(&self, post: &Post) -> Result<Option<String>> {
        let found = self.own_addresses(vec![Spot::from(post)]).await?;
        Ok(found.into_iter().next().flatten())
    }

    /// The address of each of these, as [`address`](Self::address) gives it. It takes as many questions as one that is as deep.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn addresses_of<'p>(&self, posts: impl IntoIterator<Item = &'p Post>) -> Result<Vec<Option<String>>> {
        self.addresses(posts.into_iter().map(Spot::from).collect()).await
    }

    /// The address of each, as [`address`](Self::address) gives it.
    async fn addresses(&self, spots: Vec<Spot>) -> Result<Vec<Option<String>>> {
        let fronts: Vec<_> = spots
            .iter()
            .map(|spot| {
                self.front(&spot.language)
                    .filter(|_| self.fronts.get(&spot.language) == Some(&spot.id))
            })
            .collect();
        let own = self.own_addresses(spots).await?;
        Ok(fronts.into_iter().zip(own).map(|(front, own)| front.or(own)).collect())
    }

    /// The address of each, as [`own_address`](Self::own_address) gives it. The pages above them are read level by level, so it
    /// takes as many queries as there are levels, however many entries there are.
    async fn own_addresses(&self, spots: Vec<Spot>) -> Result<Vec<Option<String>>> {
        /// An address so far, from its end, and the page above that is still to come.
        struct Way {
            front: String,
            parts: Vec<String>,
            parent: Option<Id>,
        }
        let begin = |spot: Spot| {
            let has_address = |ty: &&PostType| ty.name == spot.post_type && !ty.hidden && !ty.only_inside;
            let ty = self.types.iter().find(has_address)?;
            let way = Way {
                front: self.front(&spot.language)?,
                parts: vec![spot.slug],
                parent: spot.parent.filter(|_| ty.hierarchical),
            };
            Some((ty, way))
        };
        let mut ways: Vec<_> = spots.into_iter().map(begin).collect();
        let mut above: BTreeMap<Id, (String, Option<Id>)> = BTreeMap::new();
        for _ in 1..DEEPEST {
            let next = ways.iter().flatten().filter_map(|(_, way)| way.parent);
            let unknown: BTreeSet<Id> = next.filter(|id| !above.contains_key(id)).collect();
            let unknown: Vec<_> = unknown.into_iter().map(Scalar::Id).collect();
            for some in unknown.chunks(MAX_LIMIT as usize) {
                let query = Query::new(Kind::Post)
                    .filter(Filter::In {
                        target: Target::Column("id".into()),
                        values: some.to_vec(),
                    })
                    .limit(MAX_LIMIT);
                for row in self.storage.rows(&query, &["slug", "parent_id"]).await? {
                    let slug = row.text("slug").unwrap_or_default().to_owned();
                    above.insert(row.id, (slug, row.id_in("parent_id")));
                }
            }
            for spot in &mut ways {
                let Some((_, way)) = spot else { continue };
                let Some(id) = way.parent else { continue };
                if let Some((slug, parent)) = above.get(&id) {
                    way.parts.push(slug.clone());
                    way.parent = *parent;
                } else {
                    *spot = None;
                }
            }
            if !ways.iter().flatten().any(|(_, way)| way.parent.is_some()) {
                break;
            }
        }
        let address = |(ty, mut way): (&PostType, Way)| {
            // Too deep, or something on the way has no slug.
            if way.parent.is_some() || way.parts.iter().any(String::is_empty) {
                return None;
            }
            if ty.name != "page" {
                way.parts.push(ty.name.clone());
            }
            way.parts.reverse();
            Some(format!("{}/{}", way.front.trim_end_matches('/'), way.parts.join("/")))
        };
        Ok(ways.into_iter().map(|way| way.and_then(address)).collect())
    }

    /// What is at an address, given as its parts: `/about/history` is `["about", "history"]`, decoded. It can have another
    /// address, which visitors should be sent to: [`Shown::address`], and [`posts`](Self::posts) for the newest posts.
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
            let Some(front) = self.fronts.get(tag) else {
                return Ok(At::Newest(tag.clone()));
            };
            let query = published("page", tag).column_eq("id", Scalar::Id(*front)).limit(1);
            let found = self.storage.query(&query).await?.records.pop();
            return Ok(match (found, self.front(tag)) {
                (Some(record), Some(address)) => {
                    self.entry((Post::from_record(&record)?, record.updated_at), address)
                        .await?
                }
                // It was taken off the site a moment ago.
                _ => At::Newest(tag.clone()),
            });
        };
        if rest.len() == 1 && slug == POSTS {
            return Ok(At::Newest(tag.clone()));
        }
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
        let posts = crate::content::all(self.storage, query).await?;
        let changed: Vec<Timestamp> = posts.iter().map(|record| record.updated_at).collect();
        let posts: Vec<Post> = posts.iter().map(Post::from_record).collect::<Result<_>>()?;
        let addresses = self.own_addresses(posts.iter().map(Spot::from).collect()).await?;
        for (found, address) in posts.into_iter().zip(changed).zip(addresses) {
            if address.as_deref() == Some(&wanted) {
                let front = self.front(tag).filter(|_| self.is_front(&found.0));
                return self.entry(found, front.unwrap_or(wanted)).await;
            }
        }
        let places = if ty == "page" { rest } else { &rest[1..] };
        let now = self.moved(ty, tag, places).await?;
        now.map(At::Moved).ok_or(Error::NotFound)
    }

    /// Where the entry is now that was at an address before. Its last part, and each page above it, can have moved on its
    /// own (record 0016).
    ///
    /// This is also asked for every address that never was. That takes one query.
    async fn moved(&self, ty: &str, tag: &LanguageTag, parts: &[String]) -> Result<Option<String>> {
        /// Something with a name in a page: an entry that is there, or the line of one that was.
        struct Step {
            id: Id,
            parent: Option<Id>,
            slug: String,
            is_there: bool,
        }
        let left = self.storage.places_left(ty, tag, parts).await?;
        if left.is_empty() {
            return Ok(None);
        }
        // The type was looked up by its name, or it's a page.
        let has_levels = self.types.iter().any(|one| one.name == ty && one.hierarchical);
        let query = Query::new(Kind::Post)
            .column_eq("type", Scalar::Text(ty.to_owned()))
            .column_eq("language", Scalar::Text(tag.as_str().to_owned()))
            .filter(Filter::In {
                target: Target::Column("slug".into()),
                values: parts.iter().cloned().map(Scalar::Text).collect(),
            })
            .limit(MAX_LIMIT);
        let there = self
            .storage
            .rows(&query, &["slug", "parent_id", "status", "published_at"])
            .await?;
        let holds = |row: &Row| {
            let was_public = matches!(row.values.get("published_at"), Some(Scalar::Timestamp(_)));
            was_public && row.text("status") != Some(PostStatus::Trash.as_str())
        };
        let steps = there.iter().map(|row| Step {
            id: row.id,
            parent: row.id_in("parent_id"),
            slug: row.text("slug").unwrap_or_default().to_owned(),
            is_there: holds(row),
        });
        let lines = left.iter().map(|line| Step {
            id: line.entry,
            parent: line.parent,
            slug: line.slug.clone(),
            is_there: false,
        });
        let steps: Vec<_> = steps.chain(lines).collect();
        let is_under = |parent: Option<Id>, above: &Option<BTreeSet<Id>>| match (parent, above) {
            _ if !has_levels => true,
            (None, None) => true,
            (Some(parent), Some(above)) => above.contains(&parent),
            _ => false,
        };
        let Some((last, before)) = parts.split_last() else {
            return Ok(None);
        };
        // The pages that ever were at this place, from the top. `None` is above all of them. `held` is the one that is there.
        let (mut above, mut held) = (None, None);
        for part in before {
            let here = || steps.iter().filter(|step| step.slug == *part);
            held = here()
                .find(|step| step.is_there && is_under(step.parent, &held))
                .map(|step| BTreeSet::from([step.id]));
            let all: BTreeSet<Id> = here()
                .filter(|step| is_under(step.parent, &above))
                .map(|step| step.id)
                .collect();
            if all.is_empty() {
                return Ok(None);
            }
            if held.is_none() {
                // Nothing is under it, which isn't the same as above everything.
                held = Some(BTreeSet::new());
            }
            above = Some(all);
        }
        // Somebody else's address, although nobody can see it now. That says nothing, also not where others went.
        if steps
            .iter()
            .any(|step| step.slug == *last && step.is_there && is_under(step.parent, &held))
        {
            return Ok(None);
        }
        // What is still under a page that moved comes first, and then what moved last.
        let still = steps[..there.len()]
            .iter()
            .filter(|step| step.slug == *last && is_under(step.parent, &above))
            .map(|step| step.id);
        let gone = left
            .iter()
            .filter(|line| line.slug == *last && !line.taken && is_under(line.parent, &above))
            .map(|line| line.entry);
        let candidates: Vec<Id> = still.chain(gone).collect();
        let query = Query::new(Kind::Post)
            .column_eq("status", Scalar::Text(PostStatus::Publish.as_str().into()))
            .filter(Filter::In {
                target: Target::Column("id".into()),
                values: candidates.iter().copied().map(Scalar::Id).collect(),
            })
            .limit(MAX_LIMIT);
        if candidates.is_empty() {
            return Ok(None);
        }
        let mut found = self
            .storage
            .rows(&query, &["type", "language", "slug", "parent_id"])
            .await?;
        found.sort_by_key(|row| candidates.iter().position(|id| *id == row.id));
        let spot = |row: &Row| Ok(Spot::of(row, row.text("language").unwrap_or_default().parse()?));
        let spots = found.iter().map(spot).collect::<Result<Vec<_>>>()?;
        Ok(self.addresses(spots).await?.into_iter().flatten().next())
    }

    /// A published entry by its ID, with its content and without its pictures.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] when visitors can't see it.
    pub async fn with_id(&self, id: Id) -> Result<Shown> {
        let found = self.storage.load(Kind::Post, id).await?.ok_or(Error::NotFound)?;
        let post = Post::from_record(&found)?;
        if post.status != PostStatus::Publish {
            return Err(Error::NotFound);
        }
        let address = self.address(&post).await?.ok_or(Error::NotFound)?;
        shown((post, found.updated_at), address, &self.elements)
    }

    /// The published template with this id. It has no address.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] when visitors can't see it, and an error when storage fails.
    pub async fn template_with_id(&self, id: Id) -> Result<Shown> {
        let found = self.storage.load(Kind::Post, id).await?.ok_or(Error::NotFound)?;
        let post = Post::from_record(&found)?;
        if post.status != PostStatus::Publish || post.post_type != template::TYPE {
            return Err(Error::NotFound);
        }
        shown((post, found.updated_at), String::new(), &self.elements)
    }

    /// Where a link leads that somebody wrote before the page there became the front page. `None` for every other link.
    #[must_use]
    pub fn sent_on(&self, link: &str) -> Option<String> {
        let end = link.find(['?', '#']).unwrap_or(link.len());
        let (path, rest) = link.split_at(end);
        let front = self.before.get(decoded(path)?.trim_end_matches('/'))?;
        Some(format!("{front}{rest}"))
    }

    /// The page that an entry is on, for the rules of templates.
    #[must_use]
    pub fn spot(&self, post: &Post) -> template::Spot {
        if self.is_front(post) {
            template::Spot::Chosen(post.translation_group)
        } else {
            template::Spot::Entry(post.post_type.clone(), Some(post.translation_group))
        }
    }

    /// The page that the newest posts are on in a language, for the rules of templates.
    #[must_use]
    pub fn spot_of_posts(&self, tag: &LanguageTag) -> template::Spot {
        if self.fronts.contains_key(tag) {
            template::Spot::Posts
        } else {
            template::Spot::Front
        }
    }

    async fn entry(&self, post: (Post, Timestamp), address: String) -> Result<At> {
        Ok(At::Entry(Box::new(self.filled(post, address).await?)))
    }

    /// All that visitors get of an entry.
    async fn filled(&self, post: (Post, Timestamp), address: String) -> Result<Shown> {
        let mut shown = shown(post, address, &self.elements)?;
        if !self.before.is_empty() {
            shown.page.send_links_on(&|link| self.sent_on(link));
        }
        let main = main_picture(&shown.post.fields).map(|placed| placed.id);
        let shared = picture_in(&shown.post.fields, SEARCH_PICTURE).map(|placed| placed.id);
        let shown_there = shown.page.picture_ids();
        let used: Vec<_> = shown_there.chain(main).chain(shared).collect();
        shown.pictures = media::with_ids(self.storage, used).await?;
        shown.icons = icon_set::shown_with(self.storage, shown.page.own_icons()).await?;
        Ok(shown)
    }

    /// The newest posts in a language, after `after` from [`Newest::older`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] when `after` isn't a place in the list.
    pub async fn newest(&self, tag: &LanguageTag, after: Option<&str>, limit: u32) -> Result<Newest> {
        self.newest_of("post", tag, after, limit).await
    }

    /// The same for entries of another type. Nothing for one that visitors can't see.
    ///
    /// # Errors
    ///
    /// As [`Visitors::newest`].
    pub async fn newest_of(&self, ty: &str, tag: &LanguageTag, after: Option<&str>, limit: u32) -> Result<Newest> {
        let mut query = published(ty, tag)
            .filter(Filter::IsNotNull(Target::Column("published_at".into())))
            .order_by("published_at", true)
            .limit(limit);
        if let Some(after) = after {
            query = query.after(given::place(after)?);
        }
        let page = self.storage.query(&query).await?;
        let more = page.next.is_some();
        let mut newest = Newest::default();
        let mut posts = Vec::new();
        for record in &page.records {
            let post = Post::from_record(record)?;
            if more && let Some(at) = post.published_at {
                newest.older = Some(format!("{}.{}", at.unix_millis(), post.id));
            }
            posts.push((post, record.updated_at));
        }
        let addresses = self
            .addresses(posts.iter().map(|(post, _)| Spot::from(post)).collect())
            .await?;
        for (post, address) in posts.into_iter().zip(addresses) {
            if let Some(address) = address {
                newest.posts.push(shown(post, address, &self.elements)?);
            }
        }
        // In a list, only the main pictures are shown. Another can stand for the page where somebody shares it.
        let mut used = Vec::new();
        for shown in &newest.posts {
            let shared = shared_picture(&shown.post.fields);
            used.extend(shown.main_picture().into_iter().chain(shared).map(|placed| placed.id));
        }
        let pictures = media::with_ids(self.storage, used).await?;
        for shown in &mut newest.posts {
            shown.pictures = pictures.clone();
        }
        Ok(newest)
    }

    /// Whether visitors can see any page.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn has_pages(&self, tag: &LanguageTag) -> Result<bool> {
        Ok(!self.storage.rows(&top_pages(tag, 1), &[]).await?.is_empty())
    }

    /// Whether visitors can see any post.
    async fn has_posts(&self, tag: &LanguageTag) -> Result<bool> {
        let query = published("post", tag).limit(1);
        Ok(!self.storage.rows(&query, &[]).await?.is_empty())
    }

    /// Whether visitors can see anything at all. Until then a site only shows the page that every new one has, without menus.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn has_anything(&self) -> Result<bool> {
        for language in &self.languages {
            for ty in self.types.iter().filter(|ty| !ty.hidden) {
                let one = published(&ty.name, &language.tag).limit(1);
                if !self.storage.rows(&one, &[]).await?.is_empty() {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// The published pages that are under no other: what each is called and its address, in their order. The front page has no
    /// name here when it has no title.
    async fn pages(&self, tag: &LanguageTag, limit: u32) -> Result<Vec<(Option<String>, String)>> {
        let query = top_pages(tag, limit);
        let rows = self
            .storage
            .rows(&query, &["type", "title", "slug", "parent_id"])
            .await?;
        let spots = rows.iter().map(|row| Spot::of(row, tag.clone())).collect();
        let addresses = self.addresses(spots).await?;
        let pages = rows.iter().zip(&addresses);
        let pages = pages.filter_map(|(row, address)| Some((row, address.as_deref()?)));
        let names = self.names(pages).await?;
        Ok(names.into_iter().zip(addresses.into_iter().flatten()).collect())
    }

    /// Whether visitors can choose between languages.
    #[must_use]
    pub const fn has_languages(&self) -> bool {
        self.languages.len() > 1
    }

    /// The published pages that an entry is under, from the top. The front page is under none.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn above(&self, shown: &Shown) -> Result<Vec<Above>> {
        let has_levels = |ty: &PostType| ty.name == shown.post.post_type && ty.hierarchical;
        let can_be_under = |_: &Id| !self.is_front(&shown.post) && self.types.iter().any(has_levels);
        let mut parent = shown.post.parent_id.filter(can_be_under);
        let mut address = shown.address.as_str();
        let mut above = Vec::new();
        for _ in 1..DEEPEST {
            let (Some(id), Some((of_parent, _))) = (parent, address.rsplit_once('/')) else {
                break;
            };
            address = of_parent;
            let query = Query::new(Kind::Post).column_eq("id", Scalar::Id(id)).limit(1);
            let columns = ["title", "status", "parent_id"];
            let Some(row) = self.storage.rows(&query, &columns).await?.pop() else {
                break;
            };
            // The front page is above everything already.
            let is_front = self.fronts.get(&shown.post.language) == Some(&id);
            if row.text("status") == Some(PostStatus::Publish.as_str()) && !is_front {
                let name = self.names([(&row, address)]).await?.pop();
                above.push(Above {
                    title: name.flatten().unwrap_or_default(),
                    address: address.to_owned(),
                });
            }
            parent = row.id_in("parent_id");
        }
        above.reverse();
        Ok(above)
    }

    /// The one of several versions that is for everyone who reads none of their languages: the one in the main language, or
    /// else the first. `None` when there's only one.
    #[must_use]
    pub fn default_of<'t, T>(&self, versions: &'t [(LanguageTag, T)]) -> Option<&'t T> {
        let main = versions.iter().find(|(tag, _)| *tag == self.main);
        let first = || {
            let mut tags = self.languages.iter().map(|language| &language.tag);
            tags.find_map(|tag| versions.iter().find(|(other, _)| other == tag))
        };
        (versions.len() > 1)
            .then(|| main.or_else(first).map(|(_, version)| version))
            .flatten()
    }

    /// The other languages that an entry is published in.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn versions(&self, post: &Post) -> Result<Vec<OtherVersion>> {
        let query = published_in(post.translation_group);
        let columns = ["type", "language", "slug", "parent_id"];
        let mut others = self.storage.rows(&query, &columns).await?;
        others.retain(|other| other.id != post.id);
        if others.is_empty() {
            return Ok(Vec::new());
        }
        let hidden = self.hidden(query).await?;
        let tag = |row: &Row| row.text("language").unwrap_or_default().parse::<LanguageTag>();
        let tags: Vec<_> = others.iter().map(tag).collect::<Result<_>>()?;
        let spots = others.iter().zip(&tags).map(|(row, tag)| Spot::of(row, tag.clone()));
        let addresses = self.addresses(spots.collect()).await?;
        let found = tags.into_iter().zip(addresses).zip(&others);
        let version = |((language, address), row): ((LanguageTag, Option<String>), &Row)| {
            Some(OtherVersion {
                language,
                address: address?,
                is_hidden: hidden.contains(&row.id),
            })
        };
        Ok(found.filter_map(version).collect())
    }
}

/// The published pages that are under no other, in their order.
pub(crate) fn top_pages(tag: &LanguageTag, limit: u32) -> Query {
    published("page", tag)
        .filter(Filter::IsNull(Target::Column("parent_id".into())))
        .order_by("menu_order", false)
        .limit(limit)
}

/// The published versions of what has this translation group: one for each language at most.
fn published_in(group: Id) -> Query {
    Query::new(Kind::Post)
        .column_eq("translation_group", Scalar::Id(group))
        .column_eq("status", Scalar::Text(PostStatus::Publish.as_str().into()))
        .limit(MAX_LIMIT)
}

fn published(post_type: &str, tag: &LanguageTag) -> Query {
    Query::new(Kind::Post)
        .column_eq("type", Scalar::Text(post_type.to_owned()))
        .column_eq("status", Scalar::Text(PostStatus::Publish.as_str().into()))
        .column_eq("language", Scalar::Text(tag.as_str().to_owned()))
}

fn shown((mut post, changed): (Post, Timestamp), address: String, elements: &Elements) -> Result<Shown> {
    let page = match post.fields.get(CONTENT) {
        Some(page) => Page::from_json(page, elements)?,
        None => Page::empty(elements.clone()),
    };
    let has_own_title = !post.title.trim().is_empty();
    post.title = called(&post.title, &page).unwrap_or_default();
    Ok(Shown {
        post,
        has_own_title,
        page,
        address,
        pictures: Pictures::default(),
        icons: Icons::default(),
        changed,
    })
}

/// The start of what a page says, for whoever gets no better description of it.
#[must_use]
pub fn description_of(page: &Page) -> String {
    start_of(&page.to_plain_text(), SUMMARY)
}

/// A path without its `%C3%A6`. `None` when that is no text.
fn decoded(path: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.as_bytes();
    while let [first, after @ ..] = rest {
        let code = after.get(..2).filter(|_| *first == b'%');
        let code = code.and_then(|code| u8::from_str_radix(std::str::from_utf8(code).ok()?, 16).ok());
        bytes.push(code.unwrap_or(*first));
        rest = if code.is_some() { &after[2..] } else { after };
    }
    String::from_utf8(bytes).ok()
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
