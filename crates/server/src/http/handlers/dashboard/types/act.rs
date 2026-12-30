//! What people do to a content type.

use componentor_core::Error;
use componentor_core::operations::types::{TypeChanged, TypeEdit};
use fluent_bundle::FluentArgs;
use laravel::http::StatusCode;
use laravel::prelude::*;
use serde_json::{Map, Value as Json, json};

use super::super::content::{self, Desk, caller, list_of, no, say_no, sent, value};
use super::super::visit::{Visit, go};
use super::chosen::settings;
use super::{PAGE, on_site, page_of};
use crate::api::ServerHost;

pub async fn act(
    Params((name, action)): Params<(String, String)>,
    host: Inject<ServerHost>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let (types, me) = (desk.types(), &caller(person));
    let sent = sent(&visit.request);
    let page = page_of(&name);
    let change = || value(&sent, "change").and_then(|id| id.parse().ok());
    let version = value(&sent, "version").and_then(|version| version.parse::<u64>().ok());
    // The script asks for JSON, and goes on where it is.
    if value(&sent, "by_script").is_some() {
        let mut fields = Vec::new();
        let result = match action.as_str() {
            "edit" => match read(value(&sent, "edits").unwrap_or_default()) {
                Ok(edits) => {
                    fields.extend(edits.iter().filter_map(|edit| match edit {
                        TypeEdit::Change { field, .. } => Some(field.clone()),
                        _ => None,
                    }));
                    types.change(me, &name, &edits).await
                }
                Err(error) => Err(error),
            },
            "undo" => match change() {
                Some(change) => types.undo(me, &name, change).await,
                None => return visit.missing().await,
            },
            _ => return visit.missing().await,
        };
        return answer(&visit, &fields, result).await;
    }
    match (action.as_str(), version) {
        ("publish", Some(seen)) => match types.publish(me, &name, seen).await {
            Ok(done) => {
                let details = &done.details;
                if details.is_built_in {
                    visit.say("type-published")?;
                } else {
                    let args = FluentArgs::from_iter([("name", details.label.as_str())]);
                    visit.say_with("type-published-now", &args)?;
                }
                go(if value(&sent, "then") == Some("write") {
                    list_of(&name)
                } else {
                    page
                }
                .as_str())
            }
            Err(error) => no(&visit, error, &page).await,
        },
        ("discard", Some(seen)) => match types.discard(me, &name, seen).await {
            Ok(_) => {
                visit.say("type-discarded")?;
                go(&page)
            }
            Err(error) => no(&visit, error, &page).await,
        },
        ("delete", _) => match types.delete(me, &name).await {
            Ok(()) => {
                visit.say("type-deleted")?;
                go(PAGE)
            }
            Err(Error::Invalid(_)) => {
                visit.warn("type-has-entries")?;
                go(&page)
            }
            Err(error) => no(&visit, error, &page).await,
        },
        ("design" | "list", _) => {
            let made = async {
                let ty = on_site::live(&desk, &name).await?;
                if action == "design" {
                    on_site::design(&desk, person, &ty).await
                } else {
                    let args = FluentArgs::from_iter([("name", ty.label.as_str())]);
                    let address = visit
                        .text_with("type-list-address", &args)
                        .unwrap_or_else(|_| ty.label.clone());
                    on_site::list(&desk, person, &ty, &address).await
                }
            };
            match made.await {
                Ok(id) => go(&content::page_of(id)),
                Err(error) => no(&visit, error, &page).await,
            }
        }
        ("undo", _) => {
            let Some(change) = change() else {
                return visit.missing().await;
            };
            let history = format!("{page}/history");
            match types.undo(me, &name, change).await {
                Ok(_) => {
                    visit.say("type-undone")?;
                    go(&history)
                }
                Err(error) => no(&visit, error, &history).await,
            }
        }
        _ => visit.missing().await,
    }
}

fn read(edits: &str) -> componentor_core::Result<Vec<TypeEdit>> {
    let json: Json = serde_json::from_str(edits).map_err(|_| Error::Invalid("the edits aren't JSON".into()))?;
    TypeEdit::list_from_json(&json)
}

/// What came of it, for the script: the change, to take it back by, what is new, and the settings of the `fields` that it changed
/// as they were right after it. Whoever goes on from there has seen those.
async fn answer(
    visit: &Visit,
    fields: &[String],
    result: componentor_core::Result<TypeChanged>,
) -> laravel::Result<Response> {
    let json = match result {
        Ok(done) => {
            let mut over = Vec::new();
            for one in &done.overwritten {
                let was = match &one.was {
                    Json::String(text) => text.clone(),
                    Json::Bool(yes) => visit.text(if *yes { "value-yes" } else { "value-no" })?,
                    Json::Number(number) => number.to_string(),
                    // A list of choices or a condition doesn't fit in a line. The history has it.
                    _ => String::new(),
                };
                over.push(if was.is_empty() {
                    visit.text("type-overwrote-something")?
                } else {
                    visit.text_with("type-overwrote", &FluentArgs::from_iter([("was", was)]))?
                });
            }
            let now: Map<_, _> = fields
                .iter()
                .filter_map(|field| Some((field.clone(), settings(done.details.form.get(field).ok()?.1))))
                .collect();
            json!({ "now": now, "change": done.change.map(|id| id.to_string()), "made": done.made, "over": over })
        }
        Err(Error::NotFound) => json!({ "gone": true }),
        Err(error) => {
            let text = match &error {
                Error::Invalid(says) if says.contains("name") => Some(visit.text("type-name-wrong")?),
                error => say_no(visit, error).await?,
            };
            match text {
                Some(text) => json!({ "wrong": text }),
                None => return Err(error.into()),
            }
        }
    };
    Ok((StatusCode::OK, json.to_string())
        .into_response()
        .with_header("content-type", "application/json"))
}
