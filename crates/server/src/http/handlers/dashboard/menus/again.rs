//! A window of the page about a menu that couldn't be saved, as a page of its own for whoever has no scripts: with what was
//! typed, and beside it what someone else wrote in the meantime.

use componentor_core::Id;
use componentor_core::content::Menu;
use componentor_core::content::menu::{Goes, MenuItem, places};
use laravel::prelude::*;
use serde::Serialize;

use super::super::content::{Desk, caller, no, value};
use super::super::meanwhile::compare;
use super::super::visit::Visit;
use super::{PAGE, languages, page_of};
use crate::people::Person;

/// What was sent.
pub struct Again<'a> {
    action: &'a str,
    seen: u64,
    sent: &'a [(String, String)],
    item: Option<Id>,
}

impl<'a> Again<'a> {
    pub fn new(action: &'a str, seen: u64, sent: &'a [(String, String)]) -> Self {
        let item = value(sent, "item").and_then(|item| item.parse().ok());
        Self {
            action,
            seen,
            sent,
            item,
        }
    }

    /// The item that it was about.
    fn item_of<'m>(&self, menu: &'m Menu) -> Option<&'m MenuItem> {
        let all = places(&menu.items);
        all.into_iter()
            .map(|place| place.item)
            .find(|item| Some(item.id) == self.item)
    }

    /// What `menu` has in the field `name`.
    fn stored(&self, menu: &Menu, name: &str) -> Option<String> {
        if name == "name" {
            return Some(menu.name.clone());
        }
        let item = self.item_of(menu)?;
        match name.strip_prefix("name:") {
            Some(tag) => Some(item.names.get(&tag.parse().ok()?).cloned().unwrap_or_default()),
            None => match &item.to {
                Goes::Address(address) => Some(address.clone()),
                Goes::Front | Goes::Entry(_) => None,
            },
        }
    }
}

#[derive(Debug, Serialize)]
struct Field {
    name: String,
    label: String,
    value: String,
    theirs: Option<String>,
    language: Option<String>,
}

/// Show it again. `has_changed` when someone else has changed the same.
pub async fn show(
    visit: &Visit,
    person: &Person,
    desk: &Desk,
    id: Id,
    again: Again<'_>,
    has_changed: bool,
) -> laravel::Result<Response> {
    let (menus, me) = (desk.menus(), caller(person));
    let read = async {
        let was = menus.as_seen(&me, id, again.seen).await?;
        Ok::<_, componentor_core::Error>((was, menus.get(&me, id).await?.view))
    };
    let (was, now) = match read.await {
        Ok(read) => read,
        Err(error) => return no(visit, error, &page_of(id)).await,
    };
    let languages = languages().await?;
    let mut fields = Vec::new();
    for (name, mine) in again.sent {
        let language = name.strip_prefix("name:");
        let label = match (name.as_str(), language) {
            ("name", _) => visit.text("menu-name")?,
            ("address", _) => visit.text("menu-item-goes")?,
            (_, Some(tag)) => match languages.iter().find(|(known, _)| known.to_string() == tag) {
                Some((_, language)) if languages.len() > 1 => {
                    let args = fluent_bundle::FluentArgs::from_iter([("language", language.as_str())]);
                    visit.text_with("menu-item-name-in", &args)?
                }
                Some(_) => visit.text("menu-item-name")?,
                None => continue,
            },
            _ => continue,
        };
        let mine = mine.trim().to_owned();
        let (value, theirs) = match (again.stored(&was, name), again.stored(&now.menu, name)) {
            (Some(was), Some(now)) => {
                let after = compare(&was, mine, now);
                (after.value, after.theirs)
            }
            _ => (mine, None),
        };
        let theirs = match theirs {
            Some(text) if text.is_empty() => Some(visit.text("meanwhile-empty")?),
            theirs => theirs,
        };
        fields.push(Field {
            name: name.clone(),
            label,
            value,
            theirs,
            language: language.map(str::to_owned),
        });
    }
    // What it was about can be gone: then it's here to be copied.
    let is_there = now.menu.trashed_at.is_none() && (again.action == "rename" || again.item_of(&now.menu).is_some());
    if !is_there {
        visit.warn("meanwhile-gone")?;
    } else if has_changed {
        visit.warn("meanwhile-plain")?;
    }
    let data = data! {
        list => PAGE, page => page_of(id), name => now.menu.name, action => again.action, version => now.version,
        item => again.item.map(|item| item.to_string()), fields, is_there,
    };
    visit.page("menus.again", data).await
}
