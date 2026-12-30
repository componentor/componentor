//! Content types over the API.

use componentor_core::access::Caller;
use componentor_core::operations::Types;
use componentor_core::operations::types::{Effect, ListedType, TypeChange, TypeEdit};
use componentor_core::ports::Storage;
use componentor_core::{Error, Result};
use serde_json::{Value as Json, json};

use super::endpoints::OnTypes;
use super::host::ServerHost;
use super::perform::Asked;

pub(super) async fn perform<S: Storage>(
    storage: &S,
    host: &ServerHost,
    caller: &Caller,
    wanted: OnTypes,
    asked: &Asked,
) -> Result<Option<Json>> {
    let types = Types::new(storage, host);
    let name = asked.subject.as_str();
    let done = match wanted {
        OnTypes::List => return Ok(Some(listed(&types.list(caller).await?))),
        OnTypes::Create => {
            let (label, edits) = beginning(&asked.body)?;
            types.begin(caller, &label, &edits).await?
        }
        OnTypes::Get => return Ok(Some(types.get(caller, name).await?.to_json())),
        OnTypes::Change => {
            let [edits] = asked.members(["edits"])?;
            types.change(caller, name, &TypeEdit::list_from_json(edits)?).await?
        }
        OnTypes::Effects => return Ok(Some(effects(&types.effects(caller, name).await?))),
        OnTypes::Publish => types.publish(caller, name, asked.seen_number()?).await?,
        OnTypes::Discard => types.discard(caller, name, asked.seen_number()?).await?,
        OnTypes::Delete => {
            types.delete(caller, name).await?;
            return Ok(None);
        }
        OnTypes::History => {
            let changes = types.history(caller, name).await?;
            return Ok(Some(
                json!({ "changes": changes.iter().map(TypeChange::to_json).collect::<Json>() }),
            ));
        }
        OnTypes::Undo => types.undo(caller, name, asked.change()?).await?,
    };
    Ok(Some(done.to_json()))
}

/// The types, as the API and the AI tools give them.
pub(crate) fn listed(types: &[ListedType]) -> Json {
    json!({ "types": types.iter().map(ListedType::to_json).collect::<Json>() })
}

/// What publishing would take away.
pub(crate) fn effects(effects: &[Effect]) -> Json {
    json!({ "effects": effects.iter().map(Effect::to_json).collect::<Json>() })
}

/// What a new type is called, and the edits that it begins with.
fn beginning(sent: &Json) -> Result<(String, Vec<TypeEdit>)> {
    let says = || Error::Invalid("send an object with `label`, and with `edits` if it has fields already".into());
    let body = sent.as_object().ok_or_else(says)?;
    if body.keys().any(|name| !["label", "edits"].contains(&name.as_str())) {
        return Err(says());
    }
    let label = body.get("label").and_then(Json::as_str).ok_or_else(says)?;
    let edits = body.get("edits").map(TypeEdit::list_from_json).transpose()?;
    Ok((label.to_owned(), edits.unwrap_or_default()))
}
