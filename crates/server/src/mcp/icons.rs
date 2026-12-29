//! What the tools for icon sets do (record 0014).

use componentor_core::icons::ours;
use componentor_core::operations::Icons;
use componentor_core::operations::icons::{FoundIcons, IntoSet, SetView};
use componentor_core::{Error, Id};
use serde_json::{Value as Json, json};

use super::tools::Arguments;
use super::using::Using;
use crate::api::{ServerHost, icons as api};
use crate::limits::Counted;

/// How many icons of each set an answer has. More would say little that a search doesn't say better.
const MOST: usize = 50;

pub(super) async fn get(
    host: &ServerHost,
    storage: &Counted,
    using: &Using<'_>,
    arguments: &Arguments,
) -> laravel::Result<Json> {
    let (icons, caller) = (Icons::new(storage, host), &using.caller);
    let find = arguments.text("find")?.unwrap_or_default().trim();
    if arguments.text("set")?.is_some() {
        let set = arguments.id("set", "the id of an icon set")?;
        return Ok(found(&icons.find(caller, set, find, MOST).await?));
    }
    let sets = if find.is_empty() {
        icons.list(caller).await?.iter().map(SetView::to_json).collect::<Json>()
    } else {
        icons.find_all(caller, find, MOST).await?.iter().map(found).collect()
    };
    let built_in = ours().iter().filter(|icon| icon.is_about(find, "en"));
    Ok(json!({ "built_in": built_in.map(|icon| icon.name.as_str()).collect::<Json>(), "sets": sets }))
}

fn found(found: &FoundIcons) -> Json {
    let mut json = found.set.to_json();
    let one = |icon: &componentor_core::content::OwnIcon| json!({ "id": icon.id.to_string(), "name": icon.name });
    json["icons"] = found.icons.iter().map(one).collect();
    json["more"] = found.count.saturating_sub(found.icons.len()).into();
    json
}

pub(super) async fn save(
    host: &ServerHost,
    storage: &Counted,
    using: &Using<'_>,
    arguments: &Arguments,
) -> laravel::Result<Json> {
    let (icons, caller) = (Icons::new(storage, host), &using.caller);
    let name = arguments.text("name")?;
    let set: Option<Id> = match arguments.text("id")? {
        Some(_) => Some(arguments.id("id", "the id of an icon set")?),
        None => None,
    };
    let has_icons = arguments.all().get("icons").is_some_and(|icons| !icons.is_null());
    let renamed = match (set, name) {
        (Some(set), Some(name)) => Some(icons.rename(caller, set, name).await?.to_json()),
        _ => None,
    };
    if !has_icons {
        let says = || Error::Invalid("send `icons`, or `id` and `name` to give a set another name".into());
        return Ok(json!({ "set": renamed.ok_or_else(says)? }));
    }
    icons.may_add(caller).await?;
    let into = match (set, name) {
        (Some(set), _) => IntoSet::Set(set),
        (None, Some(name)) => IntoSet::New(name.to_owned()),
        (None, None) => return Err(Error::Invalid("a new set needs `name`".into()).into()),
    };
    Ok(api::add(&icons, caller, &into, arguments.all()).await?)
}
