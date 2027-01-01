//! The front page: what people and programs can do with it (record 0017).

use std::collections::BTreeMap;

use serde_json::{Value as Json, json};

use super::Host;
use super::body::actor_to_json;
use crate::access::{Access, Action, Caller};
use crate::content::{FrontPage, Post, PostStatus, front_page, post};
use crate::page::Elements;
use crate::ports::{Seq, Storage, StoredChange};
use crate::query::{Filter, MAX_LIMIT, Query, Target};
use crate::record::{Kind, Scalar};
use crate::visitors::Visitors;
use crate::{Actor, ChangeSet, Error, Id, LanguageTag, Result, Row};

/// The operations on the front page.
#[derive(Debug)]
pub struct FrontPages<'a, S, H> {
    storage: &'a S,
    host: &'a H,
}

/// A page, as far as the front page goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownPage {
    /// Its id. Of the version in the main language, if there is one.
    pub id: Id,
    /// What its versions share.
    pub translation_group: Id,
    /// Its title, as visitors see it.
    pub title: String,
    /// Where it stands. Visitors only get it when it's published.
    pub status: PostStatus,
}

/// What visitors get in one language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InLanguage {
    /// The language.
    pub language: LanguageTag,
    /// The address of the front page.
    pub address: String,
    /// The page that is there. `None` for the newest posts.
    pub page: Option<ShownPage>,
    /// The address of the newest posts.
    pub posts: String,
}

/// The front page as someone sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct FrontPageView {
    /// Its version, which a change says that it started from. 0 before anyone has chosen.
    pub version: u64,
    /// The page that was chosen. `None` for the newest posts, also when the page has been deleted.
    pub page: Option<ShownPage>,
    /// What visitors get now, in each language.
    pub languages: Vec<InLanguage>,
    /// What the caller may do with it.
    pub allowed: Vec<Action>,
}

impl FrontPageView {
    /// It as JSON.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let page = |page: &Option<ShownPage>| {
            page.as_ref()
                .map(|page| json!({ "id": page.id.to_string(), "title": page.title, "status": page.status.as_str() }))
        };
        let languages = self.languages.iter().map(|one| {
            json!({
                "language": one.language.as_str(), "address": one.address, "page": page(&one.page), "posts": one.posts,
            })
        });
        json!({
            "version": self.version,
            "page": page(&self.page),
            "languages": languages.collect::<Json>(),
            "allowed": self.allowed.iter().map(|action| action.as_str()).collect::<Json>(),
        })
    }
}

/// A change of the front page, for whoever has a page open that says what it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrontPageNews {
    /// Its position in the log. Whoever has seen it goes on from there.
    pub seq: Seq,
    /// Who did it.
    pub by: Actor,
}

impl FrontPageNews {
    /// It as JSON.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({ "front_page": true, "by": actor_to_json(&self.by) })
    }
}

const COLUMNS: [&str; 4] = ["title", "status", "language", "translation_group"];

fn page_of(row: &Row) -> Result<ShownPage> {
    Ok(ShownPage {
        id: row.id,
        translation_group: row.id_in("translation_group").ok_or(Error::NotFound)?,
        title: row.text("title").unwrap_or_default().to_owned(),
        status: row.text("status").unwrap_or_default().parse()?,
    })
}

/// The pages that visitors can open: each once, in the main language if it's there, by title.
///
/// # Errors
///
/// Returns an error when storage fails.
pub async fn published_pages<S: Storage>(storage: &S) -> Result<Vec<ShownPage>> {
    let main = crate::content::language::main(storage).await?;
    each_once(&pages_with(storage, &[PostStatus::Publish]).await?, &main)
}

/// The versions of pages that have one of `statuses`.
async fn pages_with<S: Storage>(storage: &S, statuses: &[PostStatus]) -> Result<Vec<Row>> {
    let values = statuses.iter().map(|status| Scalar::Text(status.as_str().into()));
    let is_one_of = Filter::In {
        target: Target::Column("status".into()),
        values: values.collect(),
    };
    let query = Query::new(Kind::Post)
        .column_eq("type", Scalar::Text("page".into()))
        .filter(is_one_of)
        .limit(MAX_LIMIT);
    storage.rows(&query, &COLUMNS).await
}

/// Each page of `rows` once, by title: the version that says [most](rank) about it.
fn each_once(rows: &[Row], main: &LanguageTag) -> Result<Vec<ShownPage>> {
    let mut found: BTreeMap<Option<Id>, &Row> = BTreeMap::new();
    for row in rows {
        let best = found.entry(row.id_in("translation_group")).or_insert(row);
        if rank(row, main) > rank(best, main) {
            *best = row;
        }
    }
    let mut pages: Vec<_> = found.into_values().map(page_of).collect::<Result<_>>()?;
    pages.sort_by_key(|page| (page.title.to_lowercase(), page.id));
    Ok(pages)
}

impl<'a, S: Storage, H: Host> FrontPages<'a, S, H> {
    /// The operations in `storage`.
    #[must_use]
    pub const fn new(storage: &'a S, host: &'a H) -> Self {
        Self { storage, host }
    }

    /// What the front page shows now.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller doesn't write on the site.
    pub async fn get(&self, caller: &Caller) -> Result<FrontPageView> {
        let access = Access::load(self.storage, caller).await?;
        access.check_front_page(Action::UseFrontPage)?;
        self.view(&access).await
    }

    /// What of `changes`, which follow each other in the log, `caller` may know: every change of the front page, if they may
    /// see it now, and otherwise nothing.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn news(&self, caller: &Caller, changes: &[StoredChange]) -> Result<Vec<FrontPageNews>> {
        let is_ours = |change: &&StoredChange| {
            change.event.kind == Kind::Option && change.event.action.as_deref() == Some(front_page::CHANGE)
        };
        let news: Vec<_> = changes
            .iter()
            .filter(is_ours)
            .map(|change| FrontPageNews {
                seq: change.seq,
                by: change.event.actor.clone(),
            })
            .collect();
        if news.is_empty() {
            return Ok(news);
        }
        let access = Access::load(self.storage, caller).await?;
        Ok(if access.check_front_page(Action::UseFrontPage).is_ok() {
            news
        } else {
            Vec::new()
        })
    }

    async fn view(&self, access: &Access) -> Result<FrontPageView> {
        let (chosen, row) = front_page::load(self.storage).await?;
        // Nothing on a page is read here.
        let visitors = Visitors::new(self.storage, Elements::built_in()).await?;
        let visitors = visitors.ok_or(Error::NotFound)?;
        let rows = match chosen.page() {
            Some(group) => {
                let query = Query::new(Kind::Post)
                    .column_eq("type", Scalar::Text("page".into()))
                    .column_eq("translation_group", Scalar::Id(group))
                    .limit(MAX_LIMIT);
                self.storage.rows(&query, &COLUMNS).await?
            }
            None => Vec::new(),
        };
        let best = rows.iter().max_by_key(|row| rank(row, visitors.main()));
        let page = best.map(page_of).transpose()?;
        let mut languages = Vec::new();
        for language in visitors.languages() {
            let tag = &language.tag;
            let (Some(address), Some(posts)) = (visitors.front(tag), visitors.posts(tag)) else {
                continue;
            };
            let front = visitors.front_page(tag);
            let shown = rows.iter().find(|row| Some(row.id) == front);
            languages.push(InLanguage {
                language: tag.clone(),
                address,
                page: shown.map(page_of).transpose()?,
                posts,
            });
        }
        Ok(FrontPageView {
            version: row.map_or(0, |row| row.version),
            page,
            languages,
            allowed: access.allowed_with_front_page(),
        })
    }

    /// The pages to choose from: each once, by title. Of its versions it's the one that says most about it, as in
    /// [`get`](Self::get). One that isn't published can be chosen too, and visitors get it when it is.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not choose.
    pub async fn choices(&self, caller: &Caller) -> Result<Vec<ShownPage>> {
        let access = Access::load(self.storage, caller).await?;
        access.check_front_page(Action::ChangeFrontPage)?;
        let main = crate::content::language::main(self.storage).await?;
        // Those that visitors can see have a question of their own, so that no number of drafts takes their place.
        let mut rows = pages_with(self.storage, &[PostStatus::Publish]).await?;
        let others: Vec<_> = PostStatus::ALL.into_iter().filter(|status| can_wait(*status)).collect();
        rows.extend(pages_with(self.storage, &others).await?);
        each_once(&rows, &main)
    }

    /// Choose the page that the entry `page` is a version of, or the newest posts. Visitors get it at once, and in a language
    /// where the page isn't published, they get the newest posts until it is.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, [`Error::NotFound`] when there's no such entry,
    /// [`Error::Invalid`] when it isn't a page or is in the trash, and [`Error::ReadAgain`] when someone has chosen something else
    /// since `seen`.
    pub async fn change(&self, caller: &Caller, seen: u64, page: Option<Id>) -> Result<FrontPageView> {
        let access = Access::load(self.storage, caller).await?;
        access.check_front_page(Action::ChangeFrontPage)?;
        let (before, row) = front_page::load(self.storage).await?;
        let overtaken = || Error::ReadAgain("someone else has changed the front page since. Read it again".into());
        if row.as_ref().map_or(0, |row| row.version) != seen {
            return Err(overtaken());
        }
        let after = match page {
            Some(id) => {
                let (post, _) = post::load(self.storage, id).await?.ok_or(Error::NotFound)?;
                FrontPage::Page(can_be_front(&post)?)
            }
            None => FrontPage::Posts,
        };
        if after == before {
            return self.view(&access).await;
        }
        let clocks = row.iter().flat_map(|row| row.clocks.values().copied());
        let hlc = self.host.tick(clocks.max())?;
        let mut builder = ChangeSet::builder(self.host, self.host, hlc, access.actor(), self.host.origin())?;
        front_page::save(&mut builder, row.as_ref(), after)?;
        match self.storage.apply(&builder.build()).await {
            // Two at once: the other one was first.
            Err(Error::Conflict { .. } | Error::Duplicate { .. }) => return Err(overtaken()),
            done => drop(done?),
        }
        self.view(&access).await
    }
}

/// Whether a page that isn't published can be chosen, and wait for that.
const fn can_wait(status: PostStatus) -> bool {
    !matches!(status, PostStatus::Publish | PostStatus::Trash)
}

/// Which version of a page says most about it: one that is published, and then the one in the main language.
fn rank(row: &Row, main: &LanguageTag) -> (bool, bool) {
    let is_published = row.text("status") == Some(PostStatus::Publish.as_str());
    (is_published, row.text("language") == Some(main.as_str()))
}

/// The translation group of a page that visitors can see, now or when it's published.
fn can_be_front(post: &Post) -> Result<Id> {
    if post.post_type != "page" {
        return Err(Error::Invalid("only a page can be the front page".into()));
    }
    if post.status == PostStatus::Trash {
        return Err(Error::Invalid("this page is in the trash. Restore it first".into()));
    }
    Ok(post.translation_group)
}
