//! What a plugin has beside an entry of its own type, such as how many of a product are left (record 0019, Decision 29). What
//! people write is in the fields. This is for what changes by itself, and for what a button does.

use std::collections::BTreeMap;

use componentor_core::access::Action;
use componentor_core::operations::EntryView;
use componentor_plugin_sdk::pages::About;
use laravel::prelude::*;
use serde_json::{Value, json};

use super::super::content::{Desk, draw, open, page_of};
use super::super::visit::{Visit, go};
use super::drawn::{Acted, Place, Tried};
use crate::api::ServerHost;

/// What stands after the `?`.
fn query_of(visit: &Visit) -> BTreeMap<String, String> {
    let query = visit.request.uri().query().unwrap_or_default();
    form_urlencoded::parse(query.as_bytes()).into_owned().collect()
}

/// Do something in the panel of an entry, if there is one. A plugin that is off has none.
async fn beside<Done>(
    visit: &Visit,
    entry: &EntryView,
    work: impl AsyncFnOnce(Place<'_>, String) -> laravel::Result<Done>,
) -> laravel::Result<Option<Done>> {
    let set = crate::plugins::of(&visit.request);
    let Some(ty) = set.content_type(&entry.post.post_type) else {
        return Ok(None);
    };
    let (Some(plugin), Some(panel)) = (set.plugin(&ty.plugin), &ty.about.panel) else {
        return Ok(None);
    };
    let (link, query) = (page_of(entry.id), query_of(visit));
    let place = Place {
        visit,
        plugin,
        function: &panel.function,
        actions: &panel.actions,
        link: &link,
        query: &query,
        entry: Some(About {
            id: entry.id.to_string(),
            group: entry.post.translation_group.to_string(),
            ty: entry.post.post_type.clone(),
            language: entry.post.language.as_str().to_owned(),
            is_live: entry.post.status.is_live(),
        }),
    };
    let name = panel.name.in_language(visit.language.tag()).to_owned();
    work(place, name).await.map(Some)
}

/// The panel for the page of an entry, for the template.
pub(in super::super) async fn of(visit: &Visit, entry: &EntryView, tried: Option<&Tried>) -> laravel::Result<Value> {
    let drawn = beside(visit, entry, async |place, name| {
        let page = place.ask().await?;
        let parts = page.as_ref().map(|page| place.parts(page, tried)).unwrap_or_default();
        let here = place
            .at(place.query)
            .replacen(place.link, &format!("{}/panel", place.link), 1);
        Ok(json!({ "name": name, "here": here, "has_failed": page.is_none(), "parts": parts }))
    });
    Ok(drawn.await?.unwrap_or_default())
}

/// Somebody has pressed a button or sent a form in it.
pub async fn act(
    Params(id): Params<String>,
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
    let opened = match open(&visit, person, &desk, &id).await? {
        Ok(opened) => opened,
        Err(response) => return Ok(response),
    };
    if !opened.entry.allowed.contains(&Action::Edit) {
        return visit.refused().await;
    }
    match beside(&visit, &opened.entry, async |place, _| place.act().await).await? {
        None | Some(Acted::Missing) => visit.missing().await,
        Some(Acted::Done(to)) => go(&to),
        Some(Acted::Wrong(tried)) => {
            let panel = of(&visit, &opened.entry, Some(&tried)).await?;
            let page = draw(&visit, person, &desk, &opened, panel).await?;
            Ok(page.with_status(StatusCode::UNPROCESSABLE_ENTITY))
        }
    }
}
