//! All sets, and one with its icons.

use componentor_core::access::Action;
use componentor_core::content::icon_set::MAX_NAME;
use componentor_core::icons::{Icon, ours};
use componentor_core::operations::icons::SetView;
use componentor_core::page::Icons;
use componentor_core::{Error, Id};
use fluent_bundle::FluentArgs;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::json;

use super::super::content::{Desk, caller, no, sent, value};
use super::super::visit::{Visit, go};
use super::{PAGE, Shown, page_of};
use crate::api::ServerHost;

/// How many icons of a set the list shows.
const FIRST: usize = 12;
/// How many one page shows. Those who look for another one search.
const MOST: usize = 300;
/// How many of each set are shown where one is chosen.
pub const FOR_ONE: usize = 120;

#[derive(Debug, Serialize)]
struct Row {
    id: String,
    name: String,
    count: usize,
    icons: Vec<Shown>,
}

pub async fn list(host: Inject<ServerHost>, session: Session, request: Request) -> laravel::Result<Response> {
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
    let sets = match desk.icons().list(&me).await {
        Ok(sets) => sets,
        Err(error) => return no(&visit, error, "/dashboard").await,
    };
    let mut rows = Vec::new();
    for SetView { set, .. } in &sets {
        let found = match desk.icons().find(&me, set.id, "", FIRST).await {
            Ok(found) => found,
            // Somebody has deleted it meanwhile.
            Err(Error::NotFound) => continue,
            Err(error) => return Err(error.into()),
        };
        rows.push(Row {
            id: set.id.to_string(),
            name: set.name.clone(),
            count: set.count,
            icons: found.icons.iter().map(Shown::new).collect(),
        });
    }
    let ours = ours();
    let first: Vec<_> = ours
        .iter()
        .take(FIRST)
        .map(|icon| Icon::Ours(icon).html("", "icon"))
        .collect();
    let data = data! {
        base => PAGE, sets => rows, ours => first, ours_count => ours.len(),
        may_add => desk.icons().may_add(&me).await.is_ok(),
    };
    visit.page("icons.list", data).await
}

#[laravel::query]
#[derive(Debug, Default)]
struct Asked {
    find: Option<String>,
}

/// The icons of every set, for the window in the builder where one is chosen. With what they are made of, because the
/// builder draws them itself.
pub async fn found(host: Inject<ServerHost>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return Ok(StatusCode::UNAUTHORIZED.into_response());
    };
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let asked: Asked = visit.request.query().await?;
    let find = asked.find.unwrap_or_default();
    let found = match desk.icons().find_all(&caller(person), find.trim(), FOR_ONE).await {
        Ok(found) => found,
        Err(Error::Refused(_)) => return Ok(StatusCode::FORBIDDEN.into_response()),
        Err(error) => return Err(error.into()),
    };
    let sets = found.into_iter().map(|found| {
        json!({
            "id": found.set.set.id.to_string(), "name": found.set.set.name, "more": found.count > found.icons.len(),
            "icons": Icons::new([], found.icons.into_iter().map(|icon| (icon.id, icon)).collect()).to_json(true, true),
        })
    });
    Ok(Json(json!({ "sets": sets.collect::<Vec<_>>() })).into_response())
}

pub async fn one(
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
    let asked: Asked = visit.request.query().await?;
    let find = asked.find.unwrap_or_default().trim().to_owned();
    let found = match desk.icons().find(&caller(person), id, &find, MOST).await {
        Ok(found) => found,
        Err(error) => return no(&visit, error, PAGE).await,
    };
    let may = |action| found.set.allowed.contains(&action);
    let data = data! {
        list => PAGE, base => page_of(id), id => id.to_string(), name => found.set.set.name, count => found.set.set.count,
        icons => found.icons.iter().map(Shown::new).collect::<Vec<_>>(), has_more => found.count > found.icons.len(), find,
        most_name => MAX_NAME, may_add => may(Action::AddIcon), may_rename => may(Action::ChangeIcon),
        may_delete => may(Action::DeleteIcon),
    };
    visit.page("icons.one", data).await
}

/// Give a set another name.
pub async fn rename(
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
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let sent = sent(&visit.request);
    let name = value(&sent, "name").unwrap_or_default();
    match desk.icons().rename(&caller(person), id, name).await {
        Ok(view) => {
            visit.say_with("icons-renamed", &FluentArgs::from_iter([("name", view.set.name)]))?;
            go(&page_of(id))
        }
        Err(error) => no(&visit, error, &page_of(id)).await,
    }
}
