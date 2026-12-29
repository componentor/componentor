//! What was done to a menu, with a way back from each.

use componentor_core::Id;
use componentor_core::access::Action;
use componentor_core::operations::menus::MenuChange;
use fluent_bundle::FluentArgs;
use laravel::prelude::*;
use serde::Serialize;

use super::super::content::{Desk, Names, When, Who, caller, no, user_of};
use super::super::visit::Visit;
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
    Params(id): Params<String>,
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
    visit.follow().await?;
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let me = caller(person);
    let (view, changes) = match desk.menus().get(&me, id).await {
        Ok(details) => (details.view, desk.menus().history(&me, id).await?),
        Err(error) => return no(&visit, error, PAGE).await,
    };
    let names = Names::of(changes.iter().filter_map(|change| user_of(&change.by))).await?;
    let mut lines = Vec::new();
    for change in &changes {
        let needs = match change.action.as_deref() {
            Some("change" | "discard") => Some(Action::ChangeMenu),
            Some("publish") => Some(Action::PublishMenu),
            // The trash has buttons of its own.
            _ => None,
        };
        lines.push(Line {
            change: change.change.to_string(),
            did: did(&visit, change)?,
            who: names.who(&visit, person, &change.by),
            when: When::new(&visit, change.at),
            may_undo: view.menu.trashed_at.is_none() && needs.is_some_and(|action| view.allowed.contains(&action)),
        });
    }
    let data = data! {
        list => PAGE, page => page_of(id), base => format!("{}/history", page_of(id)), name => view.menu.name, lines,
    };
    visit.page("menus.history", data).await
}

/// What was done, such as "Changed the menu: 1 added, 2 moved".
pub fn did(visit: &Visit, change: &MenuChange) -> laravel::Result<String> {
    let action = change.action.as_deref().unwrap_or("change");
    let said = visit
        .text(&format!("menu-history-{action}"))
        .or_else(|_| visit.text("menu-history-change"))?;
    let did = change.did;
    let mut parts = Vec::new();
    for (name, count) in [
        ("menu-did-added", did.added),
        ("menu-did-removed", did.removed),
        ("menu-did-moved", did.moved),
        ("menu-did-changed", did.changed),
    ] {
        if count > 0 {
            parts.push(visit.text_with(name, &FluentArgs::from_iter([("count", count)]))?);
        }
    }
    Ok(match parts.is_empty() {
        true => said,
        false => format!("{said}: {}", parts.join(", ")),
    })
}
