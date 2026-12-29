//! A window of the page about a menu that couldn't be saved, as a page of its own for whoever has no scripts: with what was
//! typed, and beside it what someone else wrote in the meantime.

use std::collections::BTreeSet;

use componentor_core::Id;
use componentor_core::content::Menu;
use componentor_core::content::menu::{Goes, MenuItem, places};
use laravel::prelude::*;
use serde::Serialize;

use super::super::content::{Desk, caller, no, value};
use super::super::meanwhile::compare;
use super::super::visit::Visit;
use super::more;
use super::one::name_of;
use super::pick::leads;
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
            None if name == "leads" => Some(leads(&item.to)),
            None if name != "address" => Some(more::stored(&item.extras, name)),
            None => match &item.to {
                Goes::Address(address) => Some(address.clone()),
                Goes::Front | Goes::Entry(_) | Goes::Heading => Some(String::new()),
            },
        }
    }

    /// Where the item leads after this, as a form says it. Whoever has written another address means it, also when someone
    /// else has let the item lead to a page since.
    fn leads(&self, was: &Menu, now: &Menu) -> Option<String> {
        let (was_to, now_to) = (self.stored(was, "leads")?, self.stored(now, "leads")?);
        let has_typed = was_to == "address" && self.stored(was, "address")? != value(self.sent, "address")?.trim();
        Some(if has_typed {
            was_to
        } else {
            compare(&was_to, value(self.sent, "leads")?.to_owned(), now_to).value
        })
    }
}

/// The names and values that go along, and what somebody else chose instead.
type Chosen = (Vec<(String, String)>, Vec<String>);

/// What was chosen and not typed goes along as it is. Where someone else has chosen something else since, theirs stays, and
/// the page says so.
fn chosen(visit: &Visit, again: &Again<'_>, was: &Menu, now: &Menu) -> laravel::Result<Chosen> {
    let (mut kept, mut theirs) = (Vec::new(), Vec::new());
    if value(again.sent, "more").is_none() {
        return Ok((kept, theirs));
    }
    kept.push(("more".to_owned(), "yes".to_owned()));
    let roles = |menu: &Menu| {
        let item = again.item_of(menu);
        let roles: Option<Vec<String>> =
            item.map(|item| item.extras.seen_by.roles().map(|role| format!("role:{role}")).collect());
        roles.unwrap_or_default()
    };
    let sent = again.sent.iter().map(|(name, _)| name.clone());
    let mut names: Vec<String> = more::FIELDS.into_iter().map(str::to_owned).collect();
    let roles: BTreeSet<_> = [
        roles(was),
        roles(now),
        sent.filter(|name| name.starts_with("role:")).collect(),
    ]
    .into_iter()
    .flatten()
    .collect();
    names.extend(roles);
    // It's only in the form of an item that opens something.
    names.retain(|name| name != "opens" || value(again.sent, name).is_some());
    for name in names {
        let mine = value(again.sent, &name).unwrap_or_default();
        let after = match (again.stored(was, &name), again.stored(now, &name)) {
            (Some(was), Some(now)) => compare(&was, mine.to_owned(), now),
            _ => compare(&String::new(), mine.to_owned(), String::new()),
        };
        let value = after.theirs.clone().unwrap_or(after.value);
        if after.theirs.is_some() {
            theirs.push(visit.text(match name.as_str() {
                "icon" | "icon_only" => "menu-item-icon",
                "picture" => "menu-item-picture",
                "opens" => "menu-opens",
                "new_tab" => "menu-new-tab",
                _ => "menu-seen-by",
            })?);
        }
        if !value.is_empty() {
            kept.push((name, value));
        }
    }
    theirs.dedup();
    Ok((kept, theirs))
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
        Ok::<_, componentor_core::Error>((was, menus.get(&me, id).await?))
    };
    let (was, details) = match read.await {
        Ok(read) => read,
        Err(error) => return no(visit, error, &page_of(id)).await,
    };
    let now = &details.view;
    let languages = languages().await?;
    let main = languages.first().map(|(tag, _)| tag);
    let leads = again.leads(&was, &now.menu);
    let mut fields = Vec::new();
    for (name, mine) in again.sent {
        let (of, language) = match name.split_once(':') {
            Some((of @ ("name" | "about"), tag)) => (of, Some(tag)),
            _ => ("", None),
        };
        let label = match (name.as_str(), language) {
            ("name", _) => visit.text("menu-name")?,
            // It's for an item that leads to an address.
            ("address", _) if leads.as_deref().is_some_and(|leads| leads != "address") => continue,
            ("address", _) => visit.text("menu-item-goes")?,
            (_, Some(tag)) => match languages.iter().find(|(known, _)| known.to_string() == tag) {
                Some((_, language)) if languages.len() > 1 => {
                    let args = fluent_bundle::FluentArgs::from_iter([("language", language.as_str())]);
                    visit.text_with(&format!("menu-item-{of}-in"), &args)?
                }
                Some(_) => visit.text(&format!("menu-item-{of}"))?,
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
            // It leads somewhere on the site now.
            Some(text) if text.is_empty() && name == "address" => match again.item_of(&now.menu) {
                Some(item) => Some(name_of(visit, &details, main, item)?),
                None => None,
            },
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
    let (chosen, theirs) = chosen(visit, &again, &was, &now.menu)?;
    // What it was about can be gone: then it's here to be copied.
    let is_there = now.menu.trashed_at.is_none() && (again.action == "rename" || again.item_of(&now.menu).is_some());
    if !is_there {
        visit.warn("meanwhile-gone")?;
    } else if has_changed {
        visit.warn("meanwhile-plain")?;
    }
    let data = data! {
        list => PAGE, page => page_of(id), name => now.menu.name, action => again.action, version => now.version,
        item => again.item.map(|item| item.to_string()), leads, fields, is_there,
        chosen, theirs,
    };
    visit.page("menus.again", data).await
}
