//! What was done to a content type, with a way back from each.

use componentor_core::access::Action;
use componentor_core::operations::types::TypeChange;
use fluent_bundle::FluentArgs;
use laravel::prelude::*;
use serde::Serialize;

use super::super::content::{Desk, Names, When, Who, caller, no, user_of};
use super::super::visit::Visit;
use super::one::name_of;
use super::{PAGE, page_of};
use crate::api::ServerHost;

#[derive(Debug, Serialize)]
struct Line {
    change: String,
    did: String,
    who: Who,
    when: When,
    may_undo: bool,
}

pub async fn show(
    Params(name): Params<String>,
    host: Inject<ServerHost>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    visit.follow().await?;
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let me = caller(person);
    let (details, changes) = match desk.types().get(&me, &name).await {
        Ok(details) => (details, desk.types().history(&me, &name).await?),
        Err(error) => return no(&visit, error, PAGE).await,
    };
    let names = Names::of(changes.iter().filter_map(|change| user_of(&change.by))).await?;
    let is_publishing = |change: &TypeChange| change.action.as_deref() == Some(Action::PublishType.as_str());
    let last_published = changes
        .iter()
        .find(|change| is_publishing(change))
        .map(|change| change.change);
    let count = changes.iter().filter(|change| is_publishing(change)).count();
    let is_made_in_one = changes
        .last()
        .is_some_and(|first| first.action.as_deref() == Some("create_type"));
    let mut lines = Vec::new();
    for change in &changes {
        let may_undo = match change.action.as_deref() {
            Some("change_type" | "discard_type") => true,
            // Only the last one, and not the one that a new type went live with.
            Some("publish_type") => {
                last_published == Some(change.change)
                    && (count > 1 || !is_made_in_one)
                    && details.allowed.contains(&Action::PublishType)
            }
            _ => false,
        };
        lines.push(Line {
            change: change.change.to_string(),
            did: did(&visit, change)?,
            who: names.who(&visit, person, &change.by),
            when: When::new(&visit, change.at),
            may_undo,
        });
    }
    let data = data! {
        list => PAGE, page => page_of(&name), base => format!("{}/history", page_of(&name)),
        name => name_of(&visit, &details)?, lines,
    };
    visit.page("types.history", data).await
}

/// What was done, such as "Changed the draft: added Phone and removed Days".
fn did(visit: &Visit, change: &TypeChange) -> laravel::Result<String> {
    let action = change.action.as_deref().unwrap_or("change_type").replace('_', "-");
    let said = visit
        .text(&format!("history-{action}"))
        .or_else(|_| visit.text("history-change-type"))?;
    let mut parts = Vec::new();
    for (name, fields) in [
        ("type-did-added", &change.added),
        ("type-did-removed", &change.removed),
        ("type-did-changed", &change.changed),
        ("type-did-moved", &change.moved),
    ] {
        if !fields.is_empty() {
            let args = FluentArgs::from_iter([("fields", fields.join(", "))]);
            parts.push(visit.text_with(name, &args)?);
        }
    }
    for what in &change.set {
        parts.push(visit.text(&format!("type-did-set-{}", what.replace('_', "-")))?);
    }
    Ok(if parts.is_empty() {
        said
    } else {
        format!("{said}: {}", parts.join("; "))
    })
}
