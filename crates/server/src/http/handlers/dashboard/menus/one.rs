//! One menu: its items as a flat list with indents, and what can be added.

use std::collections::BTreeSet;

use componentor_core::access::Action;
use componentor_core::content::Menu;
use componentor_core::content::menu::{Goes, LOCATIONS, MenuItem, Place, Shows, Step, places, step};
use componentor_core::operations::menus::{LeftOut, MenuDetails};
use componentor_core::{Error, Id, LanguageTag};
use fluent_bundle::FluentArgs;
use laravel::prelude::*;
use serde::Serialize;

use super::super::content::{Desk, Names, When, caller, no, user_of};
use super::super::visit::Visit;
use super::add;
use super::history::did;
use super::{PAGE, languages, name_of_place, page_of};
use crate::api::ServerHost;
use crate::http::handlers::visitors::{PreviewedMenu, preview_menu};
use crate::people::Person;

/// An item, as the page shows it.
#[derive(Debug, Serialize)]
pub struct Row {
    id: String,
    /// The one that it's under. Empty at the top.
    parent: String,
    level: usize,
    /// How many levels it takes with those under it.
    depth: usize,
    name: String,
    /// What it leads to: the kind, and the title or the address.
    kind: String,
    leads: String,
    /// Its own page in the dashboard.
    link: Option<String>,
    /// Why visitors don't see it, everywhere or in some languages.
    hidden: Option<String>,
    missing: Option<String>,
    /// Where it is, for whoever can't see it.
    at: String,
    /// The steps that it can take.
    steps: Vec<(&'static str, bool)>,
    /// The address to change, if it has one of its own.
    address: Option<String>,
    /// For each language: tag, name of the language, the item's own name, and what it's called without one.
    names: Vec<(String, String, String, String)>,
}

#[derive(Debug, Clone, Default)]
#[laravel::query]
pub struct Asked {
    /// What someone looks for to put in the menu.
    find: Option<String>,
    language: Option<String>,
}

pub async fn show(
    Params(id): Params<String>,
    host: Inject<ServerHost>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let Ok(id) = id.parse::<Id>() else {
        return visit.missing().await;
    };
    visit.follow().await?;
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let me = caller(person);
    let details = match desk.menus().get(&me, id).await {
        Ok(details) => details,
        Err(error) => return no(&visit, error, PAGE).await,
    };
    let asked: Asked = visit.request.query().await?;
    let find = asked.find.unwrap_or_default().trim().to_owned();
    let languages = languages().await?;
    let (view, menu) = (&details.view, &details.view.menu);
    let may = |action| view.allowed.contains(&action);
    let is_trash = menu.trashed_at.is_some();
    let addable = match is_trash {
        true => Vec::new(),
        false => add::found(&visit, person, &desk, &details, &find).await?,
    };
    let mut shown_in = Vec::new();
    for place in &view.shown_in {
        shown_in.push(name_of_place(&visit, &place.location)?);
    }
    shown_in.dedup();
    let mut free = Vec::new();
    for location in &LOCATIONS {
        if !view.shown_in.iter().any(|place| place.location == location.name) {
            free.push((location.name, name_of_place(&visit, location.name)?));
        }
    }
    let data = data! {
        list => PAGE, page => page_of(id), id => id.to_string(), name => menu.name, version => view.version,
        state => view.state(), rows => rows(&visit, &details, &languages)?, languages => languages.iter()
            .map(|(tag, name)| (tag.to_string(), name)).collect::<Vec<_>>(),
        shown_in => shown_in.join(", "), free, shows => Shows::Menu(id).to_string(),
        last => last(&visit, person, &desk, id).await?,
        find, addable, has_front => has_front(menu),
        is_trash, has_changes => menu.has_changes(), was_published => menu.published_at.is_some(),
        may_publish => may(Action::PublishMenu), may_trash => may(Action::TrashMenu),
        may_delete => may(Action::DeleteMenu),
    };
    visit.page("menus.one", data).await
}

/// The last thing that was done, which can be undone right there.
#[derive(Debug, Serialize)]
struct Last {
    change: String,
    did: String,
    who: super::super::content::Who,
    when: When,
}

async fn last(visit: &Visit, person: &Person, desk: &Desk, id: Id) -> laravel::Result<Option<Last>> {
    let last = desk.menus().last_change(&caller(person), id).await?;
    // Undoing that the menu was made is throwing it away, which has a button of its own.
    let Some(last) = last.filter(|last| last.version > 1) else {
        return Ok(None);
    };
    let names = Names::of(user_of(&last.by)).await?;
    Ok(Some(Last {
        change: last.change.to_string(),
        did: did(visit, &last)?,
        who: names.who(person, &last.by),
        when: When::new(visit, last.at),
    }))
}

fn has_front(menu: &Menu) -> bool {
    places(&menu.items).iter().any(|place| place.item.to == Goes::Front)
}

fn depth(item: &MenuItem) -> usize {
    1 + item.items.iter().map(depth).max().unwrap_or_default()
}

fn rows(visit: &Visit, details: &MenuDetails, languages: &[(LanguageTag, String)]) -> laravel::Result<Vec<Row>> {
    let items = &details.view.menu.items;
    let all = places(items);
    let mut rows = Vec::new();
    for place in &all {
        rows.push(row(visit, details, languages, items, &all, place)?);
    }
    Ok(rows)
}

fn row(
    visit: &Visit,
    details: &MenuDetails,
    languages: &[(LanguageTag, String)],
    items: &[MenuItem],
    all: &[Place<'_>],
    place: &Place<'_>,
) -> laravel::Result<Row> {
    let item = place.item;
    let main = languages.first().map(|(tag, _)| tag);
    let name = name_of(visit, details, main, item)?;
    let beside = all.iter().filter(|other| other.parent == place.parent).count();
    let mut args = FluentArgs::from_iter([("place", place.index + 1), ("of", beside)]);
    let at = match place.parent.and_then(|id| all.iter().find(|other| other.item.id == id)) {
        Some(parent) => {
            args.set("under", name_of(visit, details, main, parent.item)?);
            visit.text_with("menu-item-at-under", &args)?
        }
        None => visit.text_with("menu-item-at", &args)?,
    };
    let (mut kind, mut leads, mut link, mut hidden, mut missing) = (String::new(), String::new(), None, None, None);
    let mut address = None;
    let title = |tag: &LanguageTag| match &item.to {
        Goes::Entry(group) => details
            .entries
            .get(group)
            .and_then(|entry| entry.titles.get(tag))
            .cloned(),
        _ => None,
    };
    match &item.to {
        Goes::Front => kind = visit.text("menu-item-front")?,
        Goes::Address(own) => {
            kind = visit.text("menu-item-address")?;
            leads.clone_from(own);
            address = Some(own.clone());
        }
        Goes::Entry(group) => {
            if let Some(entry) = details.entries.get(group) {
                kind = visit
                    .text(&format!("menu-item-{}", entry.post_type))
                    .or_else(|_| visit.text("menu-item-entry"))?;
                leads.clone_from(&entry.title);
                if entry.left_out != Some(LeftOut::Deleted) {
                    link = Some(super::super::content::page_of(entry.entry));
                }
                hidden = entry
                    .left_out
                    .map(|why| visit.text(&format!("menu-item-{}", why.as_str().replace('_', "-"))))
                    .transpose()?;
                let there = entry.missing_in.iter().map(|tag| {
                    let name = languages.iter().find(|(known, _)| known == tag);
                    name.map_or_else(|| tag.to_string(), |(_, name)| name.clone())
                });
                let there: Vec<_> = there.collect();
                if !there.is_empty() {
                    let args = FluentArgs::from_iter([("languages", there.join(", "))]);
                    missing = Some(visit.text_with("menu-item-missing", &args)?);
                }
            }
        }
    }
    Ok(Row {
        id: item.id.to_string(),
        parent: place.parent.map(|id| id.to_string()).unwrap_or_default(),
        level: place.level,
        depth: depth(item),
        kind,
        // Said once is enough.
        leads: if leads == name { String::new() } else { leads },
        name,
        link,
        hidden,
        missing,
        at,
        steps: Step::ALL
            .into_iter()
            .map(|to| (to.as_str(), step(items, item.id, to).is_some()))
            .collect(),
        address,
        names: languages
            .iter()
            .map(|(tag, language)| {
                let own = item.names.get(tag).cloned().unwrap_or_default();
                (tag.to_string(), language.clone(), own, title(tag).unwrap_or_default())
            })
            .collect(),
    })
}

/// What an item is called in the main language, or else in any.
fn name_of(
    visit: &Visit,
    details: &MenuDetails,
    main: Option<&LanguageTag>,
    item: &MenuItem,
) -> laravel::Result<String> {
    let own = main.and_then(|tag| item.names.get(tag));
    if let Some(own) = own {
        return Ok(own.clone());
    }
    let name = match &item.to {
        Goes::Front => return visit.text("menu-item-front"),
        Goes::Entry(group) => details.entries.get(group).map(|entry| entry.title.clone()),
        Goes::Address(address) => Some(item.names.values().next().unwrap_or(address).clone()),
    };
    match name
        .filter(|name| !name.is_empty())
        .or_else(|| item.names.values().next().cloned())
    {
        Some(name) => Ok(name),
        None => visit.text("no-title"),
    }
}

/// The front page with the draft of the menu, in the language that is asked for.
pub async fn preview(
    Params(id): Params<String>,
    host: Inject<ServerHost>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let Ok(id) = id.parse::<Id>() else {
        return visit.missing().await;
    };
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let details = match desk.menus().preview(&caller(person), id).await {
        Ok(details) => details,
        Err(error) => return no(&visit, error, &page_of(id)).await,
    };
    let asked: Asked = visit.request.query().await?;
    let tag = asked.language.and_then(|tag| tag.parse().ok());
    in_the_sites_look(&visit, &details, tag, ("menu-preview-note", "menu-preview-back")).await
}

/// The draft of a menu in the place that it has, or else in the header. `texts` are the names of the line above the page,
/// and of the link to the page where the menu is edited.
pub async fn in_the_sites_look(
    visit: &Visit,
    details: &MenuDetails,
    tag: Option<LanguageTag>,
    texts: (&str, &str),
) -> laravel::Result<Response> {
    let known: Vec<LanguageTag> = languages().await?.into_iter().map(|(tag, _)| tag).collect();
    let tag = tag.filter(|tag| known.contains(tag)).or_else(|| known.first().cloned());
    let tag = tag.ok_or(Error::NotFound)?;
    let known: BTreeSet<&str> = LOCATIONS.iter().map(|location| location.name).collect();
    let mut shown = details.view.shown_in.iter().map(|place| place.location.as_str());
    let location = shown.find(|place| known.contains(place)).unwrap_or("header");
    let html = preview_menu(PreviewedMenu {
        items: &details.view.menu.items,
        location,
        tag: &tag,
        note: &visit.text(texts.0)?,
        back: (&visit.text(texts.1)?, &page_of(details.view.menu.id)),
        language: visit.language.tag(),
    })
    .await?;
    Ok(html
        .with_headers([("content-type", "text/html; charset=utf-8")])
        .into_response())
}
