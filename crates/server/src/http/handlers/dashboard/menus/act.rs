//! What is done to one menu. Every form comes back to the page that it was on.

use std::collections::BTreeMap;

use componentor_core::access::Caller;
use componentor_core::content::menu::{
    ANYWHERE, ExtrasEdit, Goes, MenuItem, Step, Where, places, put, take, tidy_address, tidy_name,
};
use componentor_core::operations::menus::{ItemEdit, MenuDetails, MenuEdit};
use componentor_core::page::is_link;
use componentor_core::{Error, Id, LanguageTag, Result};
use fluent_bundle::FluentArgs;
use laravel::prelude::*;

use super::super::content::{Desk, caller, no, sent, value};
use super::super::visit::{Done, Visit, go};
use super::again::{self, Again};
use super::more;
use super::one::name_of;
use super::pick::{For, goes, page_for};
use super::{Operations, PAGE, is_seen, languages, page_of};
use crate::api::ServerHost;

type Sent = [(String, String)];

pub async fn act(
    Params((id, action)): Params<(String, String)>,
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
    let sent = sent(&visit.request);
    let me = &caller(person);
    let menus = &desk.menus();
    let seen = value(&sent, "version").and_then(|version| version.parse().ok());
    let page = match value(&sent, "from") {
        Some("history") => format!("{}/history", page_of(id)),
        Some("pick") => pick_again(id, &sent),
        _ => page_of(id),
    };
    // A script stays on the page, and has what was typed.
    let is_by_script = value(&sent, "by_script").is_some();
    let (result, says) = match (action.as_str(), seen) {
        ("publish", Some(seen)) => (menus.publish(me, id, seen).await, Some("menu-published")),
        ("discard", Some(seen)) => (menus.discard(me, id, seen).await, Some("menu-discarded")),
        ("trash", _) => (menus.trash(me, id).await, Some("menu-trashed")),
        ("restore", _) => (menus.restore(me, id).await, Some("menu-restored")),
        ("undo", _) => match value(&sent, "change").and_then(|change| change.parse().ok()) {
            Some(change) => (menus.undo(me, id, change).await, Some("menu-undone")),
            None => return visit.missing().await,
        },
        ("delete", _) => {
            return match menus.delete(me, id).await {
                Ok(()) => {
                    visit.say("menu-deleted")?;
                    go(PAGE)
                }
                Err(error) => no(&visit, error, PAGE).await,
            };
        }
        // What only changes the draft says so by itself: the page shows the last change, with a way back.
        ("rename", Some(seen)) => {
            let edit = MenuEdit {
                name: value(&sent, "name").map(str::to_owned),
                ..MenuEdit::default()
            };
            (menus.change(me, id, seen, &edit).await, None)
        }
        ("step", _) => match value(&sent, "do").and_then(|asked| asked.split_once(':')) {
            Some((what @ ("remove" | "copy"), item)) => {
                let Ok(item) = item.parse() else {
                    return visit.missing().await;
                };
                return match remove_or_copy(&visit, menus, me, id, what, item).await? {
                    Ok(()) => go(&page),
                    Err(error) => no(&visit, error, &page).await,
                };
            }
            _ => (one_step(menus, me, id, &sent).await, None),
        },
        ("move", _) => (move_item(menus, me, id, &sent).await, None),
        ("add", _) => {
            if let Some(problem) = problem(&sent) {
                visit.warn(problem)?;
                return go(&pick_again(id, &sent));
            }
            return match add(&visit, menus, me, id, &sent).await? {
                Ok(next) => go(&next),
                Err(error) => no(&visit, error, &pick_again(id, &sent)).await,
            };
        }
        ("lead", Some(seen)) => {
            let bad = value(&sent, "address").is_some_and(|address| !is_link(&tidy_address(address)));
            if bad {
                visit.warn("menu-address-wrong")?;
                return go(&pick_again(id, &sent));
            }
            return match lead(&visit, menus, me, id, seen, &sent).await? {
                Ok(()) => go(&page_of(id)),
                Err(error) => no(&visit, error, &pick_again(id, &sent)).await,
            };
        }
        ("copy", _) => {
            return match copy(&visit, menus, me, id).await? {
                Ok(made) => go(&page_of(made)),
                Err(error) => no(&visit, error, PAGE).await,
            };
        }
        ("item", Some(seen)) => {
            if let Some(problem) = problem(&sent) {
                visit.warn(problem)?;
                return if is_by_script {
                    go(&page)
                } else {
                    again::show(&visit, person, &desk, id, Again::new(&action, seen, &sent), false).await
                };
            }
            (change_item(menus, me, id, seen, &sent).await, None)
        }
        _ => return visit.missing().await,
    };
    match result {
        Ok(menu) => {
            if let Some(says) = says {
                let says = match says {
                    "menu-published" if menu.view.shown_in.is_empty() => "menu-published-nowhere",
                    "menu-published" if !is_seen(&desk).await? => "menu-published-later",
                    says => says,
                };
                visit.say(says)?;
            }
            go(if action == "trash" { PAGE } else { &page })
        }
        // Without scripts the page would come back without what was typed in the window.
        Err(error @ (Error::ReadAgain(_) | Error::Invalid(_) | Error::Conflict { .. }))
            if !is_by_script && ["rename", "item"].contains(&action.as_str()) =>
        {
            let Some(seen) = seen else {
                return visit.missing().await;
            };
            let has_changed = !matches!(error, Error::Invalid(_));
            again::show(&visit, person, &desk, id, Again::new(&action, seen, &sent), has_changed).await
        }
        Err(error) => no(&visit, error, &page).await,
    }
}

/// The page where someone chooses, as it was.
fn pick_again(id: Id, sent: &Sent) -> String {
    let to = value(sent, "to").and_then(|to| to.parse().ok());
    let what = ["icon", "picture"].into_iter().find(|name| value(sent, name).is_some());
    page_for(
        id,
        what.unwrap_or("pick"),
        to.unwrap_or(For::New(Where::Last)),
        value(sent, "find").unwrap_or_default(),
    )
}

/// What is wrong with what someone chose for an item, in words that help.
fn problem(sent: &Sent) -> Option<&'static str> {
    if more::lacks_roles(sent) {
        return Some("menu-roles-none");
    }
    let has_name = || {
        let mut all = sent.iter();
        all.any(|(name, value)| name.starts_with("name:") && !tidy_name(value).is_empty())
    };
    if value(sent, "leads") == Some("heading") && !has_name() {
        return Some("menu-heading-needs-name");
    }
    wrong_address(sent)
}

/// What is wrong with an address that someone typed. A field for one is also there when the item leads
/// to something else.
fn wrong_address(sent: &Sent) -> Option<&'static str> {
    if value(sent, "leads").is_some_and(|leads| leads != "address") {
        return None;
    }
    let address = value(sent, "address")?;
    if !is_link(&tidy_address(address)) {
        return Some("menu-address-wrong");
    }
    let has_name = sent
        .iter()
        .any(|(name, value)| name.starts_with("name:") && !tidy_name(value).is_empty());
    (!has_name).then_some("menu-address-needs-name")
}

/// Where the item in a form leads.
fn goes_to(sent: &Sent) -> Option<Goes> {
    goes(value(sent, "leads")?, value(sent, "address").unwrap_or_default())
}

/// Say what was done to an item on the next page, with a way to take back just that. `fields` say where to go after it.
async fn say_done(
    visit: &Visit,
    menus: &Operations<'_>,
    me: &Caller,
    done: &MenuDetails,
    (text, name): (&str, String),
    made: Option<Id>,
    fields: Vec<(String, String)>,
) -> laravel::Result<()> {
    let id = done.view.menu.id;
    let change = menus.change_to(me, id, done.view.version).await?;
    let mut all = vec![("change".to_owned(), change.to_string())];
    all.extend(fields);
    let done = Done {
        made: made.map(|made| made.to_string()),
        undo: format!("{}/undo", page_of(id)),
        fields: all,
    };
    visit.say_done(text, &FluentArgs::from_iter([("name", name)]), done)
}

/// What an item is called in the dashboard.
async fn called(visit: &Visit, menu: &MenuDetails, item: Id) -> laravel::Result<Option<String>> {
    let languages = languages().await?;
    let main = languages.first().map(|(tag, _)| tag);
    let found = places(&menu.view.menu.items)
        .into_iter()
        .find(|place| place.item.id == item);
    found.map(|place| name_of(visit, menu, main, place.item)).transpose()
}

fn gone() -> Error {
    Error::ReadAgain("it isn't in the menu any more".into())
}

fn id_of(sent: &Sent, name: &str) -> Option<Id> {
    value(sent, name).and_then(|id| id.parse().ok())
}

/// `up`, `down`, `in` or `out`, with the item after a colon.
async fn one_step(menus: &Operations<'_>, me: &Caller, id: Id, sent: &Sent) -> Result<MenuDetails> {
    let asked = value(sent, "do").and_then(|asked| asked.split_once(':'));
    let (to, item) = asked.ok_or(Error::NotFound)?;
    let item: Id = item.parse().map_err(|_| Error::NotFound)?;
    let to = Step::ALL.into_iter().find(|step| step.as_str() == to);
    menus.step(me, id, item, to.ok_or(Error::NotFound)?).await
}

/// Take an item out, or put a copy of it after it. The next page says so, and how to take it back.
async fn remove_or_copy(
    visit: &Visit,
    menus: &Operations<'_>,
    me: &Caller,
    id: Id,
    what: &str,
    item: Id,
) -> laravel::Result<Result<()>> {
    let before = match menus.get(me, id).await {
        Ok(before) => before,
        Err(error) => return Ok(Err(error)),
    };
    let Some(name) = called(visit, &before, item).await? else {
        return Ok(Err(gone()));
    };
    let (done, text) = match what {
        "remove" => (
            remove(menus, me, id, item).await.map(|done| (done, None)),
            "menu-removed",
        ),
        _ => {
            let copied = menus.copy_item(me, id, item).await;
            (copied.map(|(done, made)| (done, Some(made))), "menu-copied")
        }
    };
    match done {
        Ok((done, made)) => say_done(visit, menus, me, &done, (text, name), made, Vec::new())
            .await
            .map(Ok),
        Err(error) => Ok(Err(error)),
    }
}

/// Take an item out. Those under it take its place, so that nobody loses more than they chose.
async fn remove(menus: &Operations<'_>, me: &Caller, id: Id, item: Id) -> Result<MenuDetails> {
    let now = menus.get(me, id).await?;
    let mut items = now.view.menu.items.clone();
    let (parent, index) = where_is(&items, item).ok_or_else(gone)?;
    let removed = take(&mut items, item).ok_or_else(gone)?;
    for (offset, under) in removed.items.into_iter().enumerate() {
        put(&mut items, parent, index + offset, under)?;
    }
    save(menus, me, &now, ItemEdit::whole(&items)).await
}

fn where_is(items: &[MenuItem], item: Id) -> Option<(Option<Id>, usize)> {
    let found = places(items).into_iter().find(|place| place.item.id == item)?;
    Some((found.parent, found.index))
}

/// Put an item under `parent`, before `before` or at the end. That is where someone dropped it, whatever others did
/// elsewhere in the meantime.
async fn move_item(menus: &Operations<'_>, me: &Caller, id: Id, sent: &Sent) -> Result<MenuDetails> {
    let now = menus.get(me, id).await?;
    let mut items = now.view.menu.items.clone();
    let (parent, before) = (id_of(sent, "parent"), id_of(sent, "before"));
    let moved = id_of(sent, "item")
        .and_then(|item| take(&mut items, item))
        .ok_or_else(gone)?;
    let is_there = |id: &Id| places(&items).iter().any(|place| place.item.id == *id);
    if parent.is_some_and(|parent| !is_there(&parent)) {
        return Err(gone());
    }
    let index = match before {
        None => ANYWHERE,
        Some(before) => match where_is(&items, before) {
            Some((there, index)) if there == parent => index,
            _ => return Err(gone()),
        },
    };
    put(&mut items, parent, index, moved)?;
    save(menus, me, &now, ItemEdit::whole(&items)).await
}

/// Put something new in, and go on choosing: what comes next goes after it.
async fn add(
    visit: &Visit,
    menus: &Operations<'_>,
    me: &Caller,
    id: Id,
    sent: &Sent,
) -> laravel::Result<Result<String>> {
    let to = value(sent, "to").and_then(|to| to.parse().ok());
    let (Some(For::New(at)), Some(leads)) = (to, goes_to(sent)) else {
        return Ok(Err(Error::NotFound));
    };
    let is_address = matches!(leads, Goes::Address(_));
    let new = ItemEdit {
        to: Some(leads),
        names: names(sent),
        ..ItemEdit::default()
    };
    let (done, made) = match menus.add(me, id, at, &new).await {
        Ok(done) => done,
        Err(error) => return Ok(Err(error)),
    };
    // An address was typed for this one item. Words can find more than one thing.
    let find = value(sent, "find").filter(|_| !is_address).unwrap_or_default();
    let name = called(visit, &done, made).await?.unwrap_or_default();
    let fields = [
        ("from", "pick".to_owned()),
        ("to", For::New(at).to_string()),
        ("find", find.to_owned()),
    ];
    let fields = fields.map(|(name, value)| (name.to_owned(), value)).into();
    say_done(visit, menus, me, &done, ("menu-added", name), Some(made), fields).await?;
    let next = match at {
        Where::First | Where::Below(_) => Where::Below(made),
        Where::Last | Where::Under(_) => at,
    };
    Ok(Ok(page_for(id, "pick", For::New(next), find)))
}

/// Let an item lead somewhere else, or give it another icon or picture, as someone saw it at `seen`. Everything else about
/// it stays.
async fn lead(
    visit: &Visit,
    menus: &Operations<'_>,
    me: &Caller,
    id: Id,
    seen: u64,
    sent: &Sent,
) -> laravel::Result<Result<()>> {
    let (to, extras) = (goes_to(sent), more::read(sent));
    let Some(item) = id_of(sent, "item").filter(|_| to.is_some() || extras != ExtrasEdit::default()) else {
        return Ok(Err(Error::NotFound));
    };
    let says = if to.is_some() {
        "menu-leads-now"
    } else {
        "menu-changed-now"
    };
    let now = match menus.get(me, id).await {
        Ok(now) => now,
        Err(error) => return Ok(Err(error)),
    };
    let all = places(&now.view.menu.items);
    let Some(place) = all.iter().find(|place| place.item.id == item) else {
        return Ok(Err(gone()));
    };
    let mut edit = ItemEdit {
        id: Some(item),
        to,
        extras,
        ..ItemEdit::default()
    };
    // An address or a heading has no title to follow, so it keeps the name that the item showed until now.
    if matches!(edit.to, Some(Goes::Address(_) | Goes::Heading)) && place.item.names.is_empty() {
        let languages = languages().await?;
        if let Some((main, _)) = languages.first() {
            edit.names
                .insert(main.clone(), name_of(visit, &now, Some(main), place.item)?);
        }
    }
    match menus.change_item(me, id, seen, &edit).await {
        Ok(done) => {
            let name = called(visit, &done, item).await?.unwrap_or_default();
            say_done(visit, menus, me, &done, (says, name), None, Vec::new())
                .await
                .map(Ok)
        }
        Err(error) => Ok(Err(error)),
    }
}

/// Make a draft with the same items, under a name that no other menu has.
async fn copy(visit: &Visit, menus: &Operations<'_>, me: &Caller, id: Id) -> laravel::Result<Result<Id>> {
    let copied = async {
        let of = menus.get(me, id).await?.view.menu.name;
        let taken: Vec<_> = menus
            .list(me, false)
            .await?
            .into_iter()
            .map(|view| view.menu.name)
            .collect();
        Ok::<_, Error>((of, taken))
    };
    let (of, taken) = match copied.await {
        Ok(copied) => copied,
        Err(error) => return Ok(Err(error)),
    };
    // It has to fit with the words around it.
    let short: String = of.chars().take(80).collect();
    let mut number = 1_u32;
    let name = loop {
        let mut args = FluentArgs::from_iter([("name", short.as_str())]);
        args.set("number", number);
        let name = visit.text_with(
            if number == 1 {
                "menu-copy-name"
            } else {
                "menu-copy-name-more"
            },
            &args,
        )?;
        if !taken.contains(&name) {
            break name;
        }
        number += 1;
    };
    match menus.copy(me, id, &name).await {
        Ok(made) => {
            visit.say_with("menu-copy-made", &FluentArgs::from_iter([("name", of)]))?;
            Ok(Ok(made.view.menu.id))
        }
        Err(error) => Ok(Err(error)),
    }
}

/// Everything that the window of an item has, as someone saw the item at `seen`.
async fn change_item(menus: &Operations<'_>, me: &Caller, id: Id, seen: u64, sent: &Sent) -> Result<MenuDetails> {
    let item = id_of(sent, "item").ok_or(Error::NotFound)?;
    let now = menus.get(me, id).await?;
    if where_is(&now.view.menu.items, item).is_none() {
        return Err(gone());
    }
    let edit = ItemEdit {
        id: Some(item),
        to: goes_to(sent),
        names: names(sent),
        extras: more::read(sent),
        items: None,
    };
    menus.change_item(me, id, seen, &edit).await
}

/// The names in a form, such as `name:en`.
fn names(sent: &Sent) -> BTreeMap<LanguageTag, String> {
    let one = |(name, value): &(String, String)| {
        let tag = name.strip_prefix("name:")?.parse().ok()?;
        Some((tag, tidy_name(value)))
    };
    sent.iter().filter_map(one).collect()
}

async fn save(menus: &Operations<'_>, me: &Caller, seen: &MenuDetails, items: Vec<ItemEdit>) -> Result<MenuDetails> {
    let edit = MenuEdit {
        items: Some(items),
        ..MenuEdit::default()
    };
    menus.change(me, seen.view.menu.id, seen.view.version, &edit).await
}
