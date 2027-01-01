//! Icon sets over the API, and what AI tools do with them (record 0014).

use componentor_core::access::Caller;
use componentor_core::content::OwnIcon;
use componentor_core::operations::icons::{Added, FoundIcons, IntoSet, NewIcon, Removed, SetView};
use componentor_core::operations::{EntryUse, Icons, Uses};
use componentor_core::ports::Storage;
use componentor_core::{Error, Id, Result};
use serde_json::{Map, Value as Json, json};

use super::endpoints::OnIcons;
use super::host::ServerHost;
use super::perform::Asked;
use crate::icons::{Brought, File, MOST_FILES, Reason, bring_in_turn};
use crate::media;

/// How many icons of a set one answer has.
const MOST: usize = 200;

pub(super) async fn perform<S: Storage>(
    storage: &S,
    host: &ServerHost,
    caller: &Caller,
    wanted: OnIcons,
    asked: &Asked,
) -> Result<Option<Json>> {
    let icons = Icons::new(storage, host);
    Ok(Some(match wanted {
        OnIcons::List => {
            let sets = icons.list(caller).await?;
            json!({ "sets": sets.iter().map(SetView::to_json).collect::<Json>() })
        }
        OnIcons::Get => {
            let find = asked.query.get("find").map_or("", String::as_str);
            whole(&icons.find(caller, asked.id()?, find, MOST).await?)
        }
        OnIcons::Add => {
            icons.may_add(caller).await?;
            let sent = asked
                .body
                .as_object()
                .ok_or_else(|| Error::Invalid("send an object with `icons`, and `name` or `set`".into()))?;
            if let Some(other) = sent
                .keys()
                .find(|key| !["icons", "name", "set"].contains(&key.as_str()))
            {
                return Err(Error::Invalid(format!(
                    "there's no {other:?} here. It takes `icons`, and `name` or `set`"
                )));
            }
            let into = match (sent.get("name"), sent.get("set")) {
                (Some(Json::String(name)), None) => IntoSet::New(name.clone()),
                (None, Some(Json::String(set))) => IntoSet::Set(set.parse().map_err(|_| Error::NotFound)?),
                _ => {
                    return Err(Error::Invalid(
                        "send `name` for a new set, or `set` with the id of one that is there".into(),
                    ));
                }
            };
            add(&icons, caller, &into, sent).await?
        }
        OnIcons::Rename => {
            let [name] = asked.members(["name"])?;
            let name = name
                .as_str()
                .ok_or_else(|| Error::Invalid("`name` must be text".into()))?;
            icons.rename(caller, asked.id()?, name).await?.to_json()
        }
        OnIcons::Uses => media::uses(&icons.uses(caller, asked.id()?).await?),
        OnIcons::Delete => {
            let also_used = match asked.query.get("also_used").map(String::as_str) {
                None => false,
                Some("true") => true,
                Some(_) => return Err(Error::Invalid("`also_used` must be `true`, or left out".into())),
            };
            return match icons.remove(caller, asked.id()?, also_used).await? {
                Removed::Gone => Ok(None),
                Removed::IsUsed(uses) => Err(Error::Invalid(format!(
                    "it's used {}. Send `also_used=true` to delete it all the same. Then those places show only the words \
                     beside it",
                    places(&uses)
                ))),
            };
        }
    }))
}

/// What uses an icon or a font, in a sentence.
pub(super) fn places(uses: &Uses) -> String {
    let entry = |one: &EntryUse| format!("in the {} {:?} ({})", one.post_type, one.title, one.entry);
    let menu = |(id, name): &(Id, String)| format!("in the menu {name:?} ({id})");
    let design = |part: &String| match part.as_str() {
        "css" => "in the CSS of the site".to_owned(),
        part => format!("in `{part}` of the design"),
    };
    let others = (uses.others > 0).then(|| format!("in {} more", uses.others));
    let all = uses
        .entries
        .iter()
        .map(entry)
        .chain(uses.menus.iter().map(menu))
        .chain(uses.design.iter().map(design))
        .chain(others);
    all.collect::<Vec<_>>().join(", ")
}

/// A set with those of its icons that were found.
fn whole(found: &FoundIcons) -> Json {
    let one = |icon: &OwnIcon| {
        let svg = icon.drawing.as_ref().map(componentor_core::icons::Drawing::file);
        json!({ "id": icon.id.to_string(), "name": icon.name, "svg": svg })
    };
    let mut json = found.set.to_json();
    json["icons"] = found.icons.iter().map(one).collect();
    json["more"] = found.count.saturating_sub(found.icons.len()).into();
    json
}

/// Read the icons in `sent`, and bring those that are icons.
pub(crate) async fn add<S: Storage>(
    icons: &Icons<'_, S, ServerHost>,
    caller: &Caller,
    into: &IntoSet,
    sent: &Map<String, Json>,
) -> Result<Json> {
    let says = || Error::Invalid("`icons` must be a list of objects with `name` and `svg`".into());
    let list = sent.get("icons").and_then(Json::as_array).ok_or_else(says)?;
    if list.len() > MOST_FILES {
        return Err(Error::Invalid(format!("send at most {MOST_FILES} icons at once")));
    }
    let mut files = Vec::new();
    for icon in list {
        let member = |name: &str| icon.get(name).and_then(Json::as_str).ok_or_else(says);
        files.push(File {
            name: format!("{}.svg", member("name")?),
            bytes: member("svg")?.into(),
        });
    }
    let brought = bring_in_turn(files).await?;
    let Brought {
        icons: new, left_out, ..
    } = brought.into_iter().next().unwrap_or_default();
    let named = |(name, why): (String, Reason)| {
        let name = name.strip_suffix(".svg").map(str::to_owned).unwrap_or(name);
        json!({ "name": name, "why": why.as_str() })
    };
    let left_out: Vec<Json> = left_out.into_iter().map(named).collect();
    if new.is_empty() {
        return Err(Error::Invalid(format!(
            "none of these can be an icon: {}",
            Json::from(left_out)
        )));
    }
    Ok(added(&icons.add(caller, into, &new as &[NewIcon]).await?, left_out))
}

fn added(added: &Added, mut left_out: Vec<Json>) -> Json {
    let late = added.left_out.iter();
    left_out.extend(late.map(|(name, why)| json!({ "name": name, "why": Reason::from(*why).as_str() })));
    let new = |(id, name): &(Id, String)| json!({ "id": id.to_string(), "name": name });
    json!({
        "set": added.set.to_json(),
        "new": added.new.iter().map(new).collect::<Json>(),
        "changed": added.changed,
        "same": added.same,
        "left_out": left_out,
    })
}
