//! The front page, where pages are listed and built (record 0017): choosing one, and saying what happens before the one that
//! visitors get is taken away.

use componentor_core::access::roles::MANAGE_OPTIONS;
use componentor_core::content::{PostStatus, post};
use componentor_core::operations::{EntryView, FrontPageView, FrontPages};
use componentor_core::visitors::Visitors;
use componentor_core::{Id, Result};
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

/// Choose this page, or the newest posts, whatever is chosen now.
pub async fn choose(desk: &Desk, person: &Person, page: Option<Id>) -> Result<FrontPageView> {
    let (pages, me) = (FrontPages::new(desk.storage(), desk.host()), caller(person));
    let now = pages.get(&me).await?;
    pages.change(&me, now.version, page).await
}

/// What the settings of a page say about it.
#[derive(Debug, Serialize)]
pub struct About {
    /// `is` when visitors get it as the front page now, `waits` when it was chosen and isn't published, `can` when it can be
    /// chosen, and `later` when it can be once it's published.
    state: &'static str,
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
        } else if visitors.front_choice().page() == Some(post.translation_group) {
            "waits"
        } else if !may {
            return Ok(None);
        } else if is_published {
            "can"
        } else {
            "later"
        };
        let offers = may && state == "can" && {
            let offer = visitors.to_offer().await?;
            offer.is_some_and(|(_, group, _)| group == post.translation_group)
        };
        Ok(Some(Self {
            state,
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
}

/// Those of `ids` that are the front page now, in any language.
pub async fn leaving(desk: &Desk, ids: &[Id]) -> laravel::Result<Vec<Leaving>> {
    let mut found = Vec::new();
    let Some(visitors) = Visitors::new(desk.storage(), desk.elements().clone()).await? else {
        return Ok(found);
    };
    for language in visitors.languages() {
        let front = visitors.front_page(&language.tag).filter(|id| ids.contains(id));
        let Some(id) = front else { continue };
        if let Some((post, _)) = post::load(desk.storage(), id).await? {
            found.push(Leaving {
                title: post.title,
                address: address(&visitors.front(&language.tag).unwrap_or_default()),
            });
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
    /// `unpublish` or `trash`.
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
