//! Menus over the API.

use componentor_core::access::Caller;
use componentor_core::content::menu::Shows;
use componentor_core::operations::Menus;
use componentor_core::operations::menus::{LocationView, MenuChange, MenuEdit, MenuView, NewMenu};
use componentor_core::ports::Storage;
use componentor_core::{Error, LanguageTag, Result};
use serde_json::{Map, Value as Json, json};

use super::endpoints::OnMenus;
use super::host::ServerHost;
use super::perform::Asked;

pub(super) async fn perform<S: Storage>(
    storage: &S,
    host: &ServerHost,
    caller: &Caller,
    wanted: OnMenus,
    asked: &Asked,
) -> Result<Option<Json>> {
    let menus = Menus::new(storage, host);
    let done = match wanted {
        OnMenus::List => {
            let trash = match asked.query.get("trash").map(String::as_str) {
                None => false,
                Some("true") => true,
                Some(_) => return Err(Error::Invalid("`trash` must be `true`, or left out".into())),
            };
            let menus = menus.list(caller, trash).await?;
            return Ok(Some(
                json!({ "menus": menus.iter().map(MenuView::to_json).collect::<Json>() }),
            ));
        }
        OnMenus::Places => return Ok(Some(places(&menus.locations(caller).await?))),
        OnMenus::Place => {
            let body = asked
                .body
                .as_object()
                .ok_or_else(|| Error::Invalid("send an object with `location` and `shows`".into()))?;
            let (location, language, shows) = placing(body)?;
            let placed = menus.place(caller, &location, language.as_ref(), shows).await?;
            return Ok(Some(places(&placed)));
        }
        OnMenus::Create => menus.create(caller, &NewMenu::from_json(&asked.body)?).await?,
        OnMenus::Get => menus.get(caller, asked.id()?).await?,
        OnMenus::Change => {
            let (seen, edit) = MenuEdit::from_json(&asked.body)?;
            menus.change(caller, asked.id()?, seen, &edit).await?
        }
        OnMenus::Publish => menus.publish(caller, asked.id()?, seen(asked)?).await?,
        OnMenus::Discard => menus.discard(caller, asked.id()?, seen(asked)?).await?,
        OnMenus::Trash => menus.trash(caller, asked.id()?).await?,
        OnMenus::Restore => menus.restore(caller, asked.id()?).await?,
        OnMenus::Delete => {
            menus.delete(caller, asked.id()?).await?;
            return Ok(None);
        }
        OnMenus::History => {
            let changes = menus.history(caller, asked.id()?).await?;
            return Ok(Some(
                json!({ "changes": changes.iter().map(MenuChange::to_json).collect::<Json>() }),
            ));
        }
        OnMenus::Undo => menus.undo(caller, asked.id()?, asked.change()?).await?,
    };
    Ok(Some(done.to_json()))
}

fn seen(asked: &Asked) -> Result<u64> {
    let [version] = asked.members(["version"])?;
    version
        .as_u64()
        .ok_or_else(|| Error::Invalid("`version` must be a number".into()))
}

/// The places for menus, as the API and the AI tools give them.
pub(crate) fn places(places: &[LocationView]) -> Json {
    json!({ "places": places.iter().map(LocationView::to_json).collect::<Json>() })
}

/// Which place, in which language, and what it shows from now on.
pub(crate) fn placing(sent: &Map<String, Json>) -> Result<(String, Option<LanguageTag>, Shows)> {
    let text = |name: &str| match sent.get(name) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::String(text)) => Ok(Some(text.as_str())),
        Some(_) => Err(Error::Invalid(format!("`{name}` must be text"))),
    };
    if let Some(other) = sent
        .keys()
        .find(|name| !["location", "language", "shows"].contains(&name.as_str()))
    {
        return Err(Error::Invalid(format!(
            "there's no {other:?} here. It takes `location`, `shows` and `language`"
        )));
    }
    let needs = |name: &str| Error::Invalid(format!("it needs `{name}`"));
    Ok((
        text("location")?.ok_or_else(|| needs("location"))?.to_owned(),
        text("language")?.map(str::parse).transpose()?,
        text("shows")?.ok_or_else(|| needs("shows"))?.parse()?,
    ))
}
