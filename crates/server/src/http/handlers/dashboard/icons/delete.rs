//! Deleting an icon or a set. It lasts, so a page of its own says first where it's used.

use componentor_core::Id;
use componentor_core::operations::icons::Removed;
use fluent_bundle::FluentArgs;
use laravel::prelude::*;

use super::super::content::{Desk, caller, no, sent, value};
use super::super::media::Used;
use super::super::visit::{Visit, go};
use super::{PAGE, Shown, page_of};
use crate::api::ServerHost;

pub async fn ask(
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
    let (icons, me) = (desk.icons(), caller(person));
    let uses = match icons.uses(&me, id).await {
        Ok(uses) => uses,
        Err(error) => return no(&visit, error, PAGE).await,
    };
    let called = icons.called(&me, [id]).await?;
    let Some((name, set)) = called.get(&id).and_then(|one| Some((&one.name, one.set?))) else {
        return visit.missing().await;
    };
    let icon = icons.with_ids(&me, [id]).await?.remove(&id);
    let count = match &icon {
        Some(_) => 1,
        None => match icons.find(&me, id, "", 0).await {
            Ok(found) => found.count,
            Err(error) => return no(&visit, error, PAGE).await,
        },
    };
    let used = Used::new(&visit, person, &desk, &uses).await?;
    let data = data! {
        list => PAGE, base => format!("{PAGE}/{id}/delete"), back => page_of(set), name, count, used,
        icon => icon.as_ref().map(Shown::new), is_set => icon.is_none(),
        set_name => icons.called(&me, [set]).await?.remove(&set).map(|set| set.name),
    };
    visit.page("icons.delete", data).await
}

pub async fn delete(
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
    let (icons, me) = (desk.icons(), caller(person));
    let called = icons.called(&me, [id]).await?.remove(&id);
    // The page that asked said that it's used, and where.
    let is_known = value(&sent(&visit.request), "also_used").is_some();
    match icons.remove(&me, id, is_known).await {
        Ok(Removed::Gone) => {
            let set = called.as_ref().and_then(|one| one.set).filter(|set| *set != id);
            let name = called.map(|one| one.name).unwrap_or_default();
            visit.say_with("icons-deleted", &FluentArgs::from_iter([("name", name)]))?;
            go(&set.map_or_else(|| PAGE.to_owned(), page_of))
        }
        // Somebody has begun to use it meanwhile. The page says where.
        Ok(Removed::IsUsed(_)) => {
            visit.warn("icons-used-now")?;
            go(&format!("{PAGE}/{id}/delete"))
        }
        Err(error) => no(&visit, error, PAGE).await,
    }
}
