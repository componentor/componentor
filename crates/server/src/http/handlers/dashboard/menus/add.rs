//! What can be put in a menu: the entries that someone may see, one for all its languages.

use std::collections::BTreeSet;

use componentor_core::content::PostStatus;
use componentor_core::content::menu::entries;
use componentor_core::operations::Find;
use componentor_core::operations::menus::MenuDetails;
use serde::Serialize;

use super::super::content::{Desk, caller, name_of, state, types_for};
use super::super::visit::Visit;
use crate::people::Person;

/// How many of each type are shown. Those who look for another one search.
const SHOWN: u32 = 12;

#[derive(Debug, Serialize)]
pub struct Addable {
    /// The type, such as Pages.
    name: String,
    entries: Vec<Entry>,
    /// Whether there are more than these.
    more: bool,
}

#[derive(Debug, Serialize)]
struct Entry {
    id: String,
    title: String,
    state: &'static str,
    is_in: bool,
}

pub async fn found(
    visit: &Visit,
    person: &Person,
    desk: &Desk,
    menu: &MenuDetails,
    search: &str,
) -> laravel::Result<Vec<Addable>> {
    let there: BTreeSet<_> = entries(&menu.view.menu.items).collect();
    let main = componentor_core::content::language::main(desk.storage()).await?;
    let mut found = Vec::new();
    for ty in types_for(person).await? {
        let find = Find {
            post_type: ty.name.clone(),
            search: Some(search.to_owned()).filter(|search| !search.is_empty()),
            limit: Some(SHOWN * 2),
            ..Find::default()
        };
        let list = desk.content().list(&caller(person), &find).await?;
        // Every version of an entry stands for all of them, so only one is shown: that in the main language, if it's here.
        let mut all = list.entries;
        all.sort_by_key(|entry| entry.post.language != main);
        let mut groups = BTreeSet::new();
        all.retain(|entry| groups.insert(entry.post.translation_group));
        let more = list.next.is_some() || all.len() > SHOWN as usize;
        all.sort_by_key(|entry| (entry.post.status != PostStatus::Publish, entry.title.to_lowercase()));
        all.truncate(SHOWN as usize);
        if all.is_empty() {
            continue;
        }
        let entry = |entry: componentor_core::operations::FoundEntry| Entry {
            id: entry.id.to_string(),
            is_in: there.contains(&entry.post.translation_group),
            state: state(entry.post.status, entry.unpublished_changes),
            title: entry.title,
        };
        found.push(Addable {
            name: name_of(visit, &ty)?,
            entries: all.into_iter().map(entry).collect(),
            more,
        });
    }
    Ok(found)
}
