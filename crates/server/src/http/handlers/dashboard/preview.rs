//! A draft that an AI tool shows to the person it talks to (record 0006, Decision 15). The link works for 15
//! minutes, for whoever has it, also without signing in.
//!
//! It shows no more than the connection and its person may see right now.

use componentor_core::Error;
use componentor_core::operations::{Content, Host as _, Menus};
use laravel::prelude::*;
use laravel::str::Uuid;

use super::content::in_the_sites_look;
use super::menus::in_the_sites_look as menu_in_the_sites_look;
use super::visit::Visit;
use crate::api::ServerHost;
use crate::changes;
use crate::connections;
use crate::people::links::{self, Purpose};

/// The previews that this browser has opened, the newest last.
const OPENED: &str = "dashboard.previews";
const MOST: usize = 20;

pub fn routes(route: &mut Router) {
    route.get("/dashboard/preview/{id}", show);
}

/// Let this browser see a preview, and give its address. Without the link, the address opens nothing.
pub fn remember(session: &Session, link: Uuid) -> String {
    let mut opened: Vec<Uuid> = session.get(OPENED).unwrap_or_default();
    opened.retain(|one| *one != link);
    opened.push(link);
    opened.drain(..opened.len().saturating_sub(MOST));
    session.put(OPENED, opened);
    format!("/dashboard/preview/{link}")
}

async fn show(
    Params(id): Params<Uuid>,
    host: Inject<ServerHost>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let opened: Vec<Uuid> = visit.session.get(OPENED).unwrap_or_default();
    let link = match opened.contains(&id) {
        true => links::get(Purpose::Preview, id).await?,
        false => None,
    };
    let connection = match link.as_ref().and_then(|link| link.connection_id) {
        Some(connection) => connections::get(connection).await?,
        None => None,
    };
    let (Some(connection), Some(entry)) = (connection, link.and_then(|link| link.entry_id)) else {
        let page = visit.page("preview-over", data! {}).await?;
        return Ok(page.with_status(StatusCode::NOT_FOUND));
    };
    let storage = componentor_store_laravel::LaravelStore::new();
    let elements = host.elements();
    let content = Content::within(&storage, &*host, elements.clone(), std::sync::Arc::default());
    let (caller, entry) = (connection.caller(), changes::id(entry));
    let found = match content.preview(&caller, entry).await {
        Ok(draft) => content.get(&caller, entry).await.map(|entry| (entry, draft)),
        Err(error) => Err(error),
    };
    let texts = ("preview-shared-note", "preview-shared-open");
    match found {
        Ok((entry, draft)) => in_the_sites_look(&visit, &entry, &draft, texts).await,
        Err(Error::NotFound | Error::Refused(_)) => {
            let menu = Menus::new(&storage, &*host).preview(&caller, entry).await;
            if let Ok(menu) = menu {
                return menu_in_the_sites_look(&visit, &menu, texts, elements).await;
            }
            let page = visit.page("preview-over", data! {}).await?;
            Ok(page.with_status(StatusCode::NOT_FOUND))
        }
        Err(error) => Err(error.into()),
    }
}
