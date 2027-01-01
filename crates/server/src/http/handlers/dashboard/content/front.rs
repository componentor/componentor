//! The front page, where pages are listed and built (record 0017): choosing one, and saying what happens before the one that
//! visitors get is taken away.

use componentor_core::access::roles::MANAGE_OPTIONS;
use componentor_core::content::{Post, PostStatus, post};
use componentor_core::operations::{EntryView, FrontPageView, FrontPages};
use componentor_core::visitors::Visitors;
use componentor_core::{Id, LanguageTag, Result};
use laravel::config::config;
use laravel::prelude::*;
use serde::Serialize;

use super::super::visit::Visit;
use super::{Desk, caller};
use crate::limits::Counted;
use crate::people::Person;

/// An address as people read it: without `https://`, and without the `/` of the front page.
pub fn address(path: &str) -> String {
    let site = config().app.url.trim_end_matches('/').to_owned();
    let host = site.split_once("://").map_or(site.as_str(), |(_, host)| host);
    format!("{host}{}", path.trim_end_matches('/'))
}

/// Choose this page, or the newest posts, whatever is chosen now. Gives what to say about it.
pub async fn choose(desk: &Desk, person: &Person, page: Option<Id>) -> Result<&'static str> {
    let (pages, me) = (FrontPages::new(desk.storage(), desk.host()), caller(person));
    let now = pages.get(&me).await?;
    Ok(chose(&pages.change(&me, now.version, page).await?, page))
}

/// What to say when `page` was chosen: whether visitors get it now, or when it's published.
pub fn chose(view: &FrontPageView, page: Option<Id>) -> &'static str {
    let is_seen = |id| {
        view.languages
            .iter()
            .flat_map(|one| &one.page)
            .any(|page| page.id == id)
    };
    match page {
        None => "one-front-posts",
        Some(id) if is_seen(id) => "one-front-page",
        Some(_) => "one-front-waits",
    }
}

/// What the settings of a page say about it.
#[derive(Debug, Serialize)]
pub struct About {
    /// `is` when visitors get it as the front page now, `waits` when it was chosen and isn't published, and `can` when it can
    /// be chosen.
    state: &'static str,
    /// Whether visitors can see it, wherever it is.
    is_published: bool,
    /// Whether choosing it takes another page away from visitors, so that it's asked about first.
    asks: bool,
    /// Whether this person may choose.
    may: bool,
    /// Whether to ask if it should be, because it's the first page of the site.
    offers: bool,
    /// The front page in its language.
    address: String,
}

impl About {
    /// `None` when there's nothing to say to this person.
    pub async fn of(
        visitors: &Visitors<'_, Counted>,
        person: &Person,
        entry: &EntryView,
    ) -> laravel::Result<Option<Self>> {
        let post = &entry.post;
        let Some(front) = visitors.front(&post.language) else {
            return Ok(None);
        };
        if post.post_type != "page" || post.status == PostStatus::Trash {
            return Ok(None);
        }
        let may = person.access.has(MANAGE_OPTIONS);
        let is_published = post.status == PostStatus::Publish;
        let state = if visitors.is_front(post) {
            "is"
        } else if visitors.is_chosen(post) {
            "waits"
        } else if !may {
            return Ok(None);
        } else {
            "can"
        };
        let asks = state == "can" && !without(visitors, post).await?.is_empty();
        let offers = may && is_published && state == "can" && {
            let offer = visitors.to_offer().await?;
            offer.is_some_and(|(_, group, _)| group == post.translation_group)
        };
        Ok(Some(Self {
            state,
            is_published,
            asks,
            may,
            offers,
            address: address(&front),
        }))
    }
}

/// A page that visitors get as the front page.
#[derive(Debug, Serialize)]
pub struct Leaving {
    title: String,
    address: String,
    /// The page that comes there when it's published, if one does.
    until: Option<String>,
}

/// The languages where a page is the front page now, and would be the newest posts with `post` chosen: it isn't published there.
async fn without(visitors: &Visitors<'_, Counted>, post: &Post) -> Result<Vec<LanguageTag>> {
    if visitors.front_choice().page().is_none() || visitors.is_chosen(post) {
        return Ok(Vec::new());
    }
    let versions = visitors.versions(post).await?;
    let mut comes: Vec<_> = versions.iter().map(|version| &version.language).collect();
    comes.extend((post.status == PostStatus::Publish).then_some(&post.language));
    let tags = visitors.languages().iter().map(|language| &language.tag);
    let goes = tags.filter(|tag| visitors.front_page(tag).is_some() && !comes.contains(tag));
    Ok(goes.cloned().collect())
}

/// The pages that visitors no longer get as the front page when this one is chosen, before it's published in their place. Nothing
/// for somebody who may not choose.
pub async fn replacing(desk: &Desk, person: &Person, page: Id) -> laravel::Result<Vec<Leaving>> {
    let mut found = Vec::new();
    if !person.access.has(MANAGE_OPTIONS) {
        return Ok(found);
    }
    let Some(visitors) = Visitors::new(desk.storage(), desk.elements().clone()).await? else {
        return Ok(found);
    };
    let Some((new, _)) = post::load(desk.storage(), page).await? else {
        return Ok(found);
    };
    // These can't be chosen, and that is said instead.
    if new.post_type != "page" || new.status == PostStatus::Trash {
        return Ok(found);
    }
    for tag in without(&visitors, &new).await? {
        found.extend(leaves(desk, &visitors, &tag, Some(new.title.clone())).await?);
    }
    Ok(found)
}

/// The page that is the front page in a language now.
async fn leaves(
    desk: &Desk,
    visitors: &Visitors<'_, Counted>,
    tag: &LanguageTag,
    until: Option<String>,
) -> Result<Option<Leaving>> {
    let Some(id) = visitors.front_page(tag) else {
        return Ok(None);
    };
    Ok(post::load(desk.storage(), id).await?.map(|(post, _)| Leaving {
        title: post.title,
        address: address(&visitors.front(tag).unwrap_or_default()),
        until,
    }))
}

/// Those of `ids` that are the front page now, in any language.
pub async fn leaving(desk: &Desk, ids: &[Id]) -> laravel::Result<Vec<Leaving>> {
    let mut found = Vec::new();
    let Some(visitors) = Visitors::new(desk.storage(), desk.elements().clone()).await? else {
        return Ok(found);
    };
    for language in visitors.languages() {
        if visitors.front_page(&language.tag).is_some_and(|id| ids.contains(&id)) {
            found.extend(leaves(desk, &visitors, &language.tag, None).await?);
        }
    }
    Ok(found)
}

/// The page that was chosen, by its translation group, when no version of it is published.
pub async fn waiting(desk: &Desk) -> laravel::Result<Option<Id>> {
    let visitors = Visitors::new(desk.storage(), desk.elements().clone()).await?;
    Ok(visitors.and_then(|visitors| {
        let mut languages = visitors.languages().iter();
        let is_seen = languages.any(|language| visitors.front_page(&language.tag).is_some());
        visitors.front_choice().page().filter(|_| !is_seen)
    }))
}

/// What somebody is about to do to the front page.
pub struct Asked<'a> {
    /// `unpublish`, `trash`, or `front-page` for choosing another.
    pub action: &'a str,
    /// Where the form goes, and what it sends when they are sure.
    pub to: &'a str,
    pub fields: Vec<(&'a str, &'a str)>,
    pub back: &'a str,
}

/// Ask first, on a page of its own, and say what visitors get then.
pub async fn ask(visit: &Visit, pages: Vec<Leaving>, asked: Asked<'_>) -> laravel::Result<Response> {
    let Asked {
        action,
        to,
        fields,
        back,
    } = asked;
    visit
        .page("content.front", data! { action, to, fields, back, pages })
        .await
}
