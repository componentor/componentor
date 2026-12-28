//! What is done to one menu. Every form comes back to the page that it was on.

use std::collections::BTreeMap;

use componentor_core::access::Caller;
use componentor_core::content::menu::{
    ANYWHERE, Goes, MAX_ITEMS, MenuItem, Step, places, put, take, tidy_address, tidy_name,
};
use componentor_core::operations::menus::{ItemEdit, MenuDetails, MenuEdit};
use componentor_core::page::is_link;
use componentor_core::{Error, Id, LanguageTag, Result};
use laravel::prelude::*;

use super::super::content::{Desk, caller, no, sent, value};
use super::super::visit::{Visit, go};
use super::again::{self, Again};
use super::{Operations, PAGE, page_of};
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
        ("step", _) => (one_step(menus, me, id, &sent).await, None),
        ("move", _) => (move_item(menus, me, id, &sent).await, None),
        ("add", _) => {
            if let Some(problem) = wrong_address(&sent) {
                visit.warn(problem)?;
                return go(&page);
            }
            (add(menus, me, id, &sent).await, None)
        }
        ("item", Some(seen)) => {
            if let Some(problem) = wrong_address(&sent) {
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
                let is_nowhere = says == "menu-published" && menu.view.shown_in.is_empty();
                let says = if is_nowhere { "menu-published-nowhere" } else { says };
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

/// What is wrong with an address that someone typed, in words that help.
fn wrong_address(sent: &Sent) -> Option<&'static str> {
    let address = value(sent, "address")?;
    if !is_link(&tidy_address(address)) {
        return Some("menu-address-wrong");
    }
    let has_name = sent
        .iter()
        .any(|(name, value)| name.starts_with("name:") && !tidy_name(value).is_empty());
    (!has_name).then_some("menu-address-needs-name")
}

fn gone() -> Error {
    Error::ReadAgain("it isn't in the menu any more".into())
}

fn id_of(sent: &Sent, name: &str) -> Option<Id> {
    value(sent, name).and_then(|id| id.parse().ok())
}

/// `up`, `down`, `in`, `out` or `remove`, with the item after a colon.
async fn one_step(menus: &Operations<'_>, me: &Caller, id: Id, sent: &Sent) -> Result<MenuDetails> {
    let asked = value(sent, "do").and_then(|asked| asked.split_once(':'));
    let (to, item) = asked.ok_or(Error::NotFound)?;
    let item: Id = item.parse().map_err(|_| Error::NotFound)?;
    if to == "remove" {
        return remove(menus, me, id, item).await;
    }
    let to = Step::ALL.into_iter().find(|step| step.as_str() == to);
    menus.step(me, id, item, to.ok_or(Error::NotFound)?).await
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

/// Put something at the end: the entries that someone ticked, the front page, or an address.
async fn add(menus: &Operations<'_>, me: &Caller, id: Id, sent: &Sent) -> Result<MenuDetails> {
    let now = menus.get(me, id).await?;
    let mut items = ItemEdit::whole(&now.view.menu.items);
    let to = |to| ItemEdit {
        to: Some(to),
        names: names(sent),
        ..ItemEdit::default()
    };
    if value(sent, "front").is_some() {
        items.push(to(Goes::Front));
    } else if let Some(address) = value(sent, "address") {
        items.push(to(Goes::Address(tidy_address(address))));
    } else {
        let entries = sent.iter().filter(|(name, _)| name == "entry").take(MAX_ITEMS);
        for entry in entries.filter_map(|(_, entry)| entry.parse().ok()) {
            items.push(to(Goes::Entry(entry)));
        }
    }
    save(menus, me, &now, items).await
}

/// Another name or address, as someone saw the item at `seen`.
async fn change_item(menus: &Operations<'_>, me: &Caller, id: Id, seen: u64, sent: &Sent) -> Result<MenuDetails> {
    let item = id_of(sent, "item").ok_or(Error::NotFound)?;
    let now = menus.get(me, id).await?;
    if where_is(&now.view.menu.items, item).is_none() {
        return Err(gone());
    }
    let edit = ItemEdit {
        id: Some(item),
        to: value(sent, "address").map(|address| Goes::Address(tidy_address(address))),
        names: names(sent),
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
