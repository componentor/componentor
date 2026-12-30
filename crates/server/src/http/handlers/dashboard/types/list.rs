//! Every content type, and making another one.

use laravel::prelude::*;
use serde::Serialize;

use super::super::content::{Desk, caller, no, sent, value};
use super::super::visit::{Visit, go};
use super::{PAGE, page_of};
use crate::api::ServerHost;

#[derive(Debug, Serialize)]
struct Row {
    name: String,
    label: String,
    state: &'static str,
}

pub async fn show(host: Inject<ServerHost>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    visit.follow().await?;
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let all = match desk.types().list(&caller(person)).await {
        Ok(all) => all,
        Err(error) => return no(&visit, error, "/dashboard").await,
    };
    let (mut own, mut built_in) = (Vec::new(), Vec::new());
    for ty in all {
        let row = Row {
            state: state(ty.is_new, ty.has_changes),
            label: match ty.name.as_str() {
                "post" => visit.text("menu-posts")?,
                "page" => visit.text("menu-pages")?,
                _ => ty.label,
            },
            name: ty.name,
        };
        if ["post", "page"].contains(&row.name.as_str()) {
            built_in.push(row);
        } else {
            own.push(row);
        }
    }
    visit.page("types.list", data! { base => PAGE, own, built_in }).await
}

/// Where a type stands, as `status()` in the templates knows it.
pub const fn state(is_new: bool, has_changes: bool) -> &'static str {
    match (is_new, has_changes) {
        (true, _) => "draft",
        (false, true) => "changed",
        (false, false) => "published",
    }
}

/// Make a content type, and go to it.
pub async fn create(host: Inject<ServerHost>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let sent = sent(&visit.request);
    let label = value(&sent, "label").unwrap_or_default();
    match desk.types().begin(&caller(person), label, &[]).await {
        Ok(made) => go(&page_of(&made.details.name)),
        Err(error) => no(&visit, error, PAGE).await,
    }
}
