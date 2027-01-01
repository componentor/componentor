//! Where a link can go, for whoever writes one: the pages and the other entries of the site, found by their titles. A link
//! has an address, so what is given for each is the one that it has, or will have when it's published.
//!
//! What a field of an entry can point at is found here too, whether it has an address or not: see [`pointing`].

mod pointing;

use std::collections::BTreeSet;

use componentor_core::content::{Post, PostStatus, post};
use componentor_core::schema::Target;
use componentor_core::visitors::{At, Visitors};
use componentor_core::{Id, LanguageTag};
use fluent_bundle::FluentArgs;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::json;

use super::content::{Desk, caller, name_of, state, types_for};
use super::menus::home_in;
use super::visit::Visit;
use crate::api::ServerHost;
use crate::http::handlers::visitors::encoded;
use crate::languages::Language;
use crate::limits::Counted;
use crate::people::Person;

/// How many of each type are given. Those who look for another one write more of its title.
const MOST: usize = 12;

pub fn routes(route: &mut Router) {
    route.get("/dashboard/leads", found);
}

#[derive(Debug, Clone, Default)]
#[laravel::query]
struct Asked {
    /// The words to look for, or the beginning of an address.
    find: Option<String>,
    /// The language of the text that the link is in.
    language: Option<String>,
    /// An address, to tell what has it.
    at: Option<String>,
    /// For a field that points at something: `posts`, `terms` or `users`.
    to: Option<String>,
    /// The types or taxonomies that it takes, with commas between them. All of them without it.
    only: Option<String>,
    /// Instead of words, the ids of what it points at, with commas between them.
    ids: Option<String>,
}

/// Something that a link can lead to.
#[derive(Debug, Serialize)]
struct Lead {
    name: String,
    /// What kind of thing it is, in words.
    kind: String,
    address: String,
    /// What a field that points at it keeps.
    id: Option<String>,
    /// Where it stands, as a name and in words, when visitors can't open it yet.
    state: Option<(&'static str, String)>,
}

async fn found(host: Inject<ServerHost>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return Ok(StatusCode::UNAUTHORIZED.into_response());
    };
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let Some(visitors) = Visitors::new(desk.storage(), desk.elements().clone()).await? else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };
    let asked: Asked = visit.request.query().await?;
    let tag = asked
        .language
        .as_deref()
        .and_then(|tag| tag.parse::<LanguageTag>().ok());
    let tag = tag.unwrap_or_else(|| visitors.main().clone());
    if let Some(at) = &asked.at {
        return Ok(Json(json!({ "at": at_address(&visit, &visitors, at).await? })).into_response());
    }
    if let Some(to) = &asked.to {
        let desk = pointing::Pointing {
            visit: &visit,
            person,
            desk: &desk,
            visitors: &visitors,
            language: &tag,
        };
        return desk.answer(to, &asked).await;
    }
    let find = asked.find.unwrap_or_default();
    // Whoever knows a part of the address writes that. An address elsewhere finds nothing.
    let find = find.trim().rsplit('/').next().unwrap_or_default();
    let mut leads = Vec::new();
    // What it's called in the dashboard finds it too.
    let is_wanted = |name: &String| name.to_lowercase().contains(&find.to_lowercase());
    let chosen = visitors.front_page(&tag);
    let mut fronts = Vec::new();
    if let Some(address) = visitors.front(&tag) {
        let page = match chosen {
            Some(id) => post::load(desk.storage(), id)
                .await?
                .map(|(page, _)| page.title)
                .filter(|title| !title.trim().is_empty()),
            None => None,
        };
        let (home, kind) = front(&visit, &tag)?;
        // It's found by both names, and called what it is.
        fronts.push((page.unwrap_or_else(|| home.clone()), kind, home, address));
    }
    if let (Some(_), Some(address)) = (chosen, visitors.posts(&tag)) {
        let (name, kind) = posts(&visit, &tag)?;
        fronts.push((name.clone(), kind, name, address));
    }
    for (name, kind, home, address) in fronts {
        if [&name, &kind, &home].into_iter().any(is_wanted) {
            leads.push(Lead {
                name,
                kind,
                address: encoded(&address),
                id: None,
                state: None,
            });
        }
    }
    let (mut more, mut without) = (false, false);
    let types = types_for(person).await?;
    let names: Vec<&str> = types.iter().map(|ty| ty.name.as_str()).collect();
    let content = desk.content();
    let mut choices = content.choices(&caller(person), &names, Some(&tag), find, MOST).await?;
    let mut posts = Vec::new();
    for ty in types {
        let Some(list) = choices.remove(&ty.name) else {
            continue;
        };
        more |= list.more;
        let mut entries = list.entries;
        entries.sort_by_key(|entry| (entry.post.status != PostStatus::Publish, entry.title.to_lowercase()));
        let kind = kind_of(&visit, &ty.name)?.map_or_else(|| name_of(&visit, &ty), Ok)?;
        // The front page is there already.
        for entry in entries.into_iter().filter(|entry| Some(entry.post.id) != chosen) {
            let is_live = entry.post.status == PostStatus::Publish;
            let post = Post {
                slug: if is_live { entry.post.slug.clone() } else { entry.slug },
                ..entry.post
            };
            posts.push((post, entry.title, kind.clone()));
        }
    }
    // All of them at once, because each is asked for with the pages above it.
    let addresses = visitors.addresses_of(posts.iter().map(|(post, ..)| post)).await?;
    for ((post, title, kind), address) in posts.into_iter().zip(addresses) {
        let Some(address) = address.filter(|_| !post.slug.is_empty()) else {
            without = true;
            continue;
        };
        let state = state(post.status, false);
        leads.push(Lead {
            name: if title.is_empty() {
                visit.text("no-title")?
            } else {
                title
            },
            kind,
            address: encoded(&address),
            id: None,
            state: match post.status {
                PostStatus::Publish => None,
                _ => Some((state, visit.text(&format!("status-{state}"))?)),
            },
        });
    }
    let mut says = Vec::new();
    for (is_so, text) in [
        (more, "menu-add-more"),
        (without, "leads-without-address"),
        (leads.is_empty() && !more && !without, "menu-add-found-nothing"),
    ] {
        if is_so {
            says.push(visit.text(text)?);
        }
    }
    Ok(Json(json!({ "found": leads, "says": says.join(" ") })).into_response())
}

/// What the entries, terms or people with these ids are called, by their ids. The ones that are gone aren't there.
pub(super) async fn called(
    visit: &Visit,
    person: &Person,
    desk: &Desk,
    visitors: &Visitors<'_, Counted>,
    to: Target,
    ids: BTreeSet<Id>,
) -> laravel::Result<Vec<(String, String)>> {
    let language = visitors.main();
    let pointing = pointing::Pointing {
        visit,
        person,
        desk,
        visitors,
        language,
    };
    let leads = pointing.called(to, ids).await?;
    Ok(leads
        .into_iter()
        .filter_map(|lead| Some((lead.id?, lead.name)))
        .collect())
}

/// What visitors see that the front page is called, and what the dashboard calls it.
fn front(visit: &Visit, tag: &LanguageTag) -> laravel::Result<(String, String)> {
    let kind = visit.text("menu-item-front")?;
    Ok((home_in(tag).unwrap_or_else(|| kind.clone()), kind))
}

/// The same for the newest posts, when they aren't the front page.
fn posts(visit: &Visit, tag: &LanguageTag) -> laravel::Result<(String, String)> {
    let kind = visit.text("front-page-newest")?;
    let name = Language::of(Some(tag.as_str()), None).text("site-posts", &FluentArgs::new());
    Ok((name.unwrap_or_else(|_| kind.clone()), kind))
}

/// What one of a type is called: ours for the ones that every site has.
fn kind_of(visit: &Visit, ty: &str) -> laravel::Result<Option<String>> {
    match ty {
        "page" | "post" => visit.text(&format!("menu-item-{ty}")).map(Some),
        _ => Ok(None),
    }
}

/// What visitors find at an address of this site.
async fn at_address(visit: &Visit, visitors: &Visitors<'_, Counted>, address: &str) -> laravel::Result<Option<Lead>> {
    let path = address.split(['?', '#']).next().unwrap_or_default();
    let Some(path) = path.strip_prefix('/').filter(|path| !path.starts_with('/')) else {
        return Ok(None);
    };
    let path = percent_encoding::percent_decode_str(path.trim_end_matches('/'));
    let Ok(path) = path.decode_utf8() else {
        return Ok(None);
    };
    let parts = |path: &str| -> Vec<String> {
        match path {
            "" => Vec::new(),
            path => path.split('/').map(str::to_owned).collect(),
        }
    };
    let mut found = visitors.at(&parts(&path)).await;
    // An old address leads to what was there, wherever that is now.
    if let Ok(At::Moved(now)) = &found {
        found = visitors.at(&parts(now.trim_start_matches('/'))).await;
    }
    let (name, kind) = match found {
        Ok(At::Newest(tag)) if visitors.front_page(&tag).is_some() => posts(visit, &tag)?,
        Ok(At::Newest(tag)) => front(visit, &tag)?,
        Ok(At::Entry(shown)) if visitors.is_front(&shown.post) => match visitors.name(&shown) {
            Some(name) => (name.to_owned(), visit.text("menu-item-front")?),
            None => front(visit, &shown.post.language)?,
        },
        Ok(At::Entry(shown)) => {
            let kind = kind_of(visit, &shown.post.post_type)?;
            (
                visitors
                    .name(&shown)
                    .map_or_else(|| visit.text("no-title"), |name| Ok(name.to_owned()))?,
                kind.map_or_else(|| visit.text("menu-item-entry"), Ok)?,
            )
        }
        Ok(At::Moved(_)) | Err(componentor_core::Error::NotFound) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    Ok(Some(Lead {
        name,
        kind,
        address: address.to_owned(),
        id: None,
        state: None,
    }))
}
