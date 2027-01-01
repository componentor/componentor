//! What a site has made itself of what is around the content of its pages (record 0005, decision 22).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value as Json;

use super::{Shown, Visitors, shown};
use crate::content::template::{self, Part, Spot};
use crate::content::{Post, PostStatus, all, icon_set, media};
use crate::page::Pictures;
use crate::ports::Storage;
use crate::query::{Filter, MAX_LIMIT, Query, Target};
use crate::record::{Kind, Scalar};
use crate::schema::CONTENT;
use crate::{Id, LanguageTag, Result, Timestamp};

/// The id of a template that nobody has made: the one that a plugin has for its own type.
pub const NOBODYS: Id = Id::from_bytes([0; 16]);

/// The templates around a page. What isn't there has the look that every site has from the start.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Parts {
    /// Above the content.
    pub header: Option<Shown>,
    /// Below it.
    pub footer: Option<Shown>,
    /// Around the content itself, or in its place on the front page and where nothing is found.
    pub main: Option<Shown>,
    /// The pictures in the CSS of the site, which is on every page.
    pub of_site: Pictures,
}

impl Parts {
    /// Those that are there.
    pub fn all(&self) -> impl Iterator<Item = &Shown> {
        self.header.iter().chain(&self.footer).chain(&self.main)
    }

    /// What there is of a part.
    #[must_use]
    pub const fn get(&self, part: Part) -> Option<&Shown> {
        match part {
            Part::Header => self.header.as_ref(),
            Part::Footer => self.footer.as_ref(),
            Part::Single | Part::List | Part::NotFound => self.main.as_ref(),
        }
    }
}

impl<S: Storage> Visitors<'_, S> {
    /// The published entries that rules are about, by their translation groups: the type and the title of each, in this language
    /// if there's a version in it.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn named(&self, groups: BTreeSet<Id>, tag: &LanguageTag) -> Result<BTreeMap<Id, (String, String)>> {
        let posts = self.published_in(groups, tag).await?;
        Ok(posts
            .into_iter()
            .map(|post| (post.translation_group, (post.post_type, post.title)))
            .collect())
    }

    /// Where the published entries of these translation groups are, in this language if there's a version in it. One that has no
    /// address isn't there.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn addresses_in(&self, groups: BTreeSet<Id>, tag: &LanguageTag) -> Result<BTreeMap<Id, String>> {
        let posts = self.published_in(groups, tag).await?;
        let addresses = self.addresses(posts.iter().map(super::Spot::from).collect()).await?;
        let all = posts.iter().zip(addresses);
        Ok(all
            .filter_map(|(post, address)| Some((post.translation_group, address?)))
            .collect())
    }

    /// One version of each, without its page.
    async fn published_in(&self, groups: BTreeSet<Id>, tag: &LanguageTag) -> Result<Vec<Post>> {
        let groups: Vec<Scalar> = groups.into_iter().map(Scalar::Id).collect();
        let mut posts = Vec::new();
        for some in groups.chunks(MAX_LIMIT as usize / 4) {
            let query = Query::new(Kind::Post)
                .filter(Filter::In {
                    target: Target::Column("translation_group".into()),
                    values: some.to_vec(),
                })
                .column_eq("status", Scalar::Text(PostStatus::Publish.as_str().into()));
            for record in all(self.storage, query).await? {
                posts.push(Post::from_record(&record)?);
            }
        }
        Ok(template::in_language(posts, tag, &self.main))
    }

    /// The pictures in the CSS that somebody wrote for the whole site.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn pictures_of_site(&self) -> Result<Pictures> {
        media::with_ids(self.storage, self.design.pictures()).await
    }

    /// What is around the page `spot` in this language, as it's published now. All of it is read at once, so a page never has the header
    /// from before a change and the footer from after it.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn parts(&self, tag: &LanguageTag, spot: &Spot) -> Result<Parts> {
        let posts = all(self.storage, template::published()).await?;
        let of_site = self.design.pictures();
        let usual = match spot {
            Spot::Entry(ty, _) => self.elements.around(ty).map(|page| (ty, page)),
            _ => None,
        };
        if posts.is_empty() && usual.is_none() {
            return Ok(Parts {
                of_site: self.pictures_of_site().await?,
                ..Parts::default()
            });
        }
        let changed: BTreeMap<Id, Timestamp> = posts.iter().map(|record| (record.id, record.updated_at)).collect();
        let posts: Vec<Post> = posts.iter().map(Post::from_record).collect::<Result<_>>()?;
        let mut posts = template::in_language(posts, tag, &self.main);
        let mut take = |part| {
            let id = template::choose(&posts, part, spot, tag);
            let place = id.and_then(|id| posts.iter().position(|post| post.id == id));
            place
                .map(|place| {
                    let post = posts.swap_remove(place);
                    let at = changed[&post.id];
                    shown((post, at), String::new(), &self.elements)
                })
                .transpose()
        };
        let mut parts = Parts {
            header: take(Part::Header)?,
            footer: take(Part::Footer)?,
            main: take(match spot {
                Spot::Front | Spot::Posts => Part::List,
                Spot::Entry(..) | Spot::Chosen(_) => Part::Single,
                Spot::NotFound => Part::NotFound,
            })?,
            of_site: Pictures::default(),
        };
        if let (None, Some((ty, page))) = (&parts.main, usual) {
            parts.main = Some(self.usual(tag, ty, page)?);
        }
        let used = |parts: &Parts| -> Vec<Id> {
            let pictures = parts.all().flat_map(|shown| shown.page.picture_ids());
            pictures.chain(of_site.iter().copied()).collect()
        };
        let pictures = media::with_ids(self.storage, used(&parts)).await?;
        parts.of_site = pictures.clone();
        let icons: Vec<Id> = parts.all().flat_map(|shown| shown.page.own_icons()).collect();
        let icons = icon_set::shown_with(self.storage, icons).await?;
        for shown in [&mut parts.header, &mut parts.footer, &mut parts.main]
            .into_iter()
            .flatten()
        {
            shown.pictures = pictures.clone();
            shown.icons = icons.clone();
            if !self.before.is_empty() {
                shown.page.send_links_on(&|link| self.sent_on(link));
            }
        }
        Ok(parts)
    }

    /// What a plugin has around the entries of this type, when the site has no template there.
    ///
    /// # Errors
    ///
    /// Returns [`Error`](crate::Error) when it can't be read.
    pub fn usual_around(&self, tag: &LanguageTag, ty: &str) -> Result<Option<Shown>> {
        let page = self.elements.around(ty);
        page.map(|page| self.usual(tag, ty, page)).transpose()
    }

    /// The page that a plugin has at an address of its own, by `<plugin>/<address>`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`](crate::Error) when it can't be read.
    pub fn page_of_plugin(&self, tag: &LanguageTag, name: &str, title: &str) -> Result<Option<Shown>> {
        let Some(page) = self.elements.page_at(name) else {
            return Ok(None);
        };
        let mut post = Post::draft(NOBODYS, tag, "page", title, name);
        post.status = PostStatus::Publish;
        post.fields.insert(CONTENT.to_owned(), page.clone());
        shown((post, Timestamp::from_unix_millis(0)), String::new(), &self.elements).map(Some)
    }

    /// The page that a plugin has around the entries of its type. No template of the site is there, so it has no id, and is called
    /// what the type is.
    fn usual(&self, tag: &LanguageTag, ty: &str, page: &Json) -> Result<Shown> {
        let mut post = Post::draft(NOBODYS, tag, template::TYPE, "", ty);
        post.status = PostStatus::Publish;
        post.fields = [
            (template::PART.to_owned(), Part::Single.as_str().into()),
            (CONTENT.to_owned(), page.clone()),
        ]
        .into_iter()
        .collect();
        shown((post, Timestamp::from_unix_millis(0)), String::new(), &self.elements)
    }
}
