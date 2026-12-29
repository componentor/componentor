//! One menu: its items as a flat list with indents.

use componentor_core::access::Action;
use componentor_core::content::Menu;
use componentor_core::content::menu::{Goes, LOCATIONS, MAX_LEVELS, MenuItem, Opens, Place, Shows, Step, places, step};
use componentor_core::operations::menus::{LeftOut, MenuDetails};
use componentor_core::{Id, LanguageTag};
use fluent_bundle::FluentArgs;
use laravel::config::config;
use laravel::prelude::*;
use serde::Serialize;

use super::super::content::{Desk, Names, When, caller, no, user_of};
use super::super::visit::Visit;
use super::history::did;
use super::more::{DRAWN, Known, More};
use super::{PAGE, languages, name_of_place, page_of};
use crate::api::ServerHost;
use crate::config::pictures::Pictures;
use crate::languages::Language;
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
    /// What it leads to: the kind, the title or the address, and both as a form says it.
    kind: String,
    leads: String,
    leads_to: String,
    icon: &'static str,
    /// The icon that was chosen for it, where as SVG. It is shown instead of the other one.
    drawn: Option<String>,
    is_heading: bool,
    /// What is worth knowing at a glance: an icon for each, and the words.
    marks: Vec<(&'static str, String)>,
    /// Everything that is chosen less often.
    more: More,
    /// Its own page in the dashboard.
    link: Option<String>,
    /// Why visitors don't see it, everywhere or in some languages, and which of the roles that it's for are gone.
    hidden: Option<String>,
    missing: Option<String>,
    gone: Option<String>,
    /// Where it is, for whoever can't see it.
    at: String,
    /// Whether something can be under it.
    may_have_more: bool,
    /// The steps that it can take.
    steps: Vec<(&'static str, bool)>,
    /// The address to change. Empty when it has none of its own.
    address: String,
    /// For each language: tag, name of the language, the item's own name, and what it's called without one.
    names: Vec<(String, String, String, String)>,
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
    let languages = languages().await?;
    let (view, menu) = (&details.view, &details.view.menu);
    let may = |action| view.allowed.contains(&action);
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
        state => view.state(), rows => rows(&visit, &details, &languages, &Known::read(&visit).await?)?, languages => languages.iter()
            .map(|(tag, name)| (tag.to_string(), name)).collect::<Vec<_>>(),
        shown_in => shown_in.join(", "), free, shows => Shows::Menu(id).to_string(),
        last => last(&visit, person, &desk, id).await?,
        is_trash => menu.trashed_at.is_some(), has_changes => menu.has_changes(), was_published => menu.published_at.is_some(),
        may_publish => may(Action::PublishMenu), may_trash => may(Action::TrashMenu),
        may_delete => may(Action::DeleteMenu), may_upload => person.access.has("upload_files"),
        largest => config().section::<Pictures>().megabytes,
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
        who: names.who(visit, person, &last.by),
        when: When::new(visit, last.at),
    }))
}

/// What the site calls its front page in a language.
pub fn home_in(tag: &LanguageTag) -> Option<String> {
    Language::of(Some(tag.as_str()), None)
        .text("site-home", &FluentArgs::new())
        .ok()
}

pub fn has_front(menu: &Menu) -> bool {
    places(&menu.items).iter().any(|place| place.item.to == Goes::Front)
}

fn depth(item: &MenuItem) -> usize {
    1 + item.items.iter().map(depth).max().unwrap_or_default()
}

fn rows(
    visit: &Visit,
    details: &MenuDetails,
    languages: &[(LanguageTag, String)],
    known: &Known,
) -> laravel::Result<Vec<Row>> {
    let items = &details.view.menu.items;
    let all = places(items);
    let mut rows = Vec::new();
    for place in &all {
        rows.push(row(visit, details, languages, known, &all, place)?);
    }
    Ok(rows)
}

fn row(
    visit: &Visit,
    details: &MenuDetails,
    languages: &[(LanguageTag, String)],
    known: &Known,
    all: &[Place<'_>],
    place: &Place<'_>,
) -> laravel::Result<Row> {
    let (items, item) = (&details.view.menu.items, place.item);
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
    let (mut address, mut icon) = (String::new(), "pages");
    let title = |tag: &LanguageTag| match &item.to {
        Goes::Entry(group) => details
            .entries
            .get(group)
            .and_then(|entry| entry.titles.get(tag))
            .cloned(),
        Goes::Front => home_in(tag),
        Goes::Address(_) | Goes::Heading => None,
    };
    match &item.to {
        Goes::Heading => {
            (kind, icon) = (visit.text("menu-item-heading")?, "heading");
            if item.items.is_empty() {
                hidden = Some(visit.text("menu-heading-alone")?);
            }
        }
        Goes::Front => (kind, icon) = (visit.text("menu-item-front")?, "home"),
        Goes::Address(own) => {
            kind = visit.text("menu-item-address")?;
            leads.clone_from(own);
            address.clone_from(own);
            icon = "link";
        }
        Goes::Entry(group) => {
            if let Some(entry) = details.entries.get(group) {
                kind = visit
                    .text(&format!("menu-item-{}", entry.post_type))
                    .or_else(|_| visit.text("menu-item-entry"))?;
                leads.clone_from(&entry.title);
                if entry.post_type != "page" {
                    icon = "posts";
                }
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
    let is_in_panel = || {
        let mut around = place.parent;
        while let Some(other) = around.and_then(|id| all.iter().find(|other| other.item.id == id)) {
            if other.parent.is_none() {
                return other.item.extras.opens == Opens::Panel;
            }
            around = other.parent;
        }
        false
    };
    let mut marks = Vec::new();
    if place.level == 0 && !item.items.is_empty() && item.extras.opens == Opens::Panel {
        marks.push(("panel", visit.text("menu-opens-panel")?));
    }
    if let Some(who) = known.who(visit, &item.extras.seen_by)? {
        marks.push(("users", who));
    }
    if item.extras.new_tab && item.to != Goes::Heading {
        marks.push(("new-tab", visit.text("menu-new-tab")?));
    }
    let gone: Vec<_> = item
        .extras
        .seen_by
        .roles()
        .filter(|role| details.gone_roles.contains(*role))
        .collect();
    let gone = match gone.len() {
        0 => None,
        // Nobody has any of them.
        count if count == item.extras.seen_by.roles().count() => Some(visit.text("menu-role-gone-all")?),
        _ => {
            let names = gone.iter().map(|role| role.as_str()).collect::<Vec<_>>().join(", ");
            Some(visit.text_with("menu-role-gone", &FluentArgs::from_iter([("roles", names)]))?)
        }
    };
    let drawn = super::more::icon(visit, details, item)?
        .map(|(_, drawn)| drawn.replace(DRAWN, &format!("tree-{}", item.id)))
        .filter(|drawn| !drawn.is_empty());
    Ok(Row {
        drawn,
        is_heading: item.to == Goes::Heading,
        marks,
        more: More::new(visit, details, known, languages, item, place.level == 0, is_in_panel())?,
        gone,
        id: item.id.to_string(),
        parent: place.parent.map(|id| id.to_string()).unwrap_or_default(),
        level: place.level,
        depth: depth(item),
        kind,
        leads,
        leads_to: super::pick::leads(&item.to),
        icon,
        may_have_more: place.level + 1 < MAX_LEVELS,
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

/// What visitors see that an item is called in the main language, or else in any.
pub fn name_of(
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
        Goes::Front => match main.and_then(home_in) {
            None => return visit.text("menu-item-front"),
            home => home,
        },
        Goes::Entry(group) => details.entries.get(group).map(|entry| entry.title.clone()),
        Goes::Address(address) => Some(item.names.values().next().unwrap_or(address).clone()),
        Goes::Heading => None,
    };
    match name
        .filter(|name| !name.is_empty())
        .or_else(|| item.names.values().next().cloned())
    {
        Some(name) => Ok(name),
        None => visit.text("no-title"),
    }
}
