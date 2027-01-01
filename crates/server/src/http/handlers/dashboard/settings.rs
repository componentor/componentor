//! Settings: the AI tools that are connected and what they may do (record 0006, Decisions 11 to 14), what the front page
//! shows (record 0017), what the site says to search engines (record 0016), and its version.

mod copy;
mod front_page;
mod search;

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use componentor_core::Error;
use componentor_core::access::roles::MANAGE_OPTIONS;
use fluent_bundle::FluentArgs;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use super::connect::{Rights, can_give, switches};
use super::visit::{Visit, confirm_first, go};
use crate::connections::addresses::Site;
use crate::connections::{self, Connection, redirects};
use crate::people::{self, Person};
use crate::refusals::Place;
use crate::updates::Updates;
use crate::{contact, site};

pub const SETTINGS: &str = "/dashboard/settings";
pub const CONNECTIONS: &str = "/dashboard/settings/connections";
pub const VERSION: &str = "/dashboard/settings/version";

pub fn routes(route: &mut Router) {
    route.get(SETTINGS, || async { go(CONNECTIONS) });
    route.get(CONNECTIONS, list);
    route.post("/dashboard/settings/ai-publishing", let_ai_publish);
    route.get(front_page::FRONT_PAGE, front_page::show);
    route.post(front_page::FRONT_PAGE, front_page::change);
    route.get(search::SEARCH, search::show);
    route.post(search::SEARCH, search::change);
    route.get(VERSION, version);
    copy::routes(route);
    route.post(VERSION, let_contact);
    route.get("/dashboard/settings/connections/{id}", show);
    route.post("/dashboard/settings/connections/{id}/rights", change);
    route.post("/dashboard/settings/connections/{id}/renew", renew);
    route.post("/dashboard/settings/connections/{id}/end", end);
}

fn page_of(id: Uuid) -> String {
    format!("{CONNECTIONS}/{id}")
}

/// A connection as the pages show it.
#[derive(Serialize)]
struct Row {
    id: Uuid,
    tool: String,
    host: String,
    this_computer: bool,
    /// Whom it acts for, if that is someone else.
    person: Option<String>,
    agreed_at: Timestamp,
    last_used_at: Timestamp,
    renew_by: Timestamp,
    unused_until: Timestamp,
    /// What it may do, in words.
    may: String,
}

fn row(visit: &Visit, one: &Connection, person: Option<String>) -> laravel::Result<Row> {
    let may = one.may();
    let mut words = Vec::new();
    for (yes, name) in [
        (may.read, "right-read-short"),
        (may.write, "right-write-short"),
        (may.trash, "right-trash-short"),
        (may.upload, "right-upload-short"),
        (may.templates, "right-templates-short"),
        (may.css, "right-css-short"),
        (may.plugins, "right-plugins-short"),
        (may.types, "right-types-short"),
        (may.publish, "right-publish-short"),
    ] {
        if yes {
            words.push(visit.text(name)?);
        }
    }
    if words.is_empty() {
        words.push(visit.text("right-nothing")?);
    }
    Ok(Row {
        id: one.id,
        tool: one.tool.clone(),
        host: redirects::host(&one.redirect_uri),
        this_computer: redirects::leads_to_this_computer(&one.redirect_uri),
        person,
        agreed_at: one.agreed_at,
        last_used_at: one.last_used_at,
        renew_by: one.renew_by,
        unused_until: one.unused_until(),
        may: words.join(", "),
    })
}

async fn list(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let may_change_site = person.access.has(MANAGE_OPTIONS);
    let (mut mine, mut others) = (Vec::new(), Vec::new());
    let mut names: HashMap<Uuid, String> = HashMap::new();
    for one in connections::list((!may_change_site).then_some(person.id)).await? {
        if one.person_id == person.id {
            mine.push(row(&visit, &one, None)?);
            continue;
        }
        if let Entry::Vacant(name) = names.entry(one.person_id) {
            let person = people::find(one.person_id).await?;
            name.insert(person.map(|person| person.name).unwrap_or_default());
        }
        others.push(row(&visit, &one, names.get(&one.person_id).cloned())?);
    }
    let site = Site::current();
    let data = data! {
        address => site.as_ref().map(Site::mcp),
        this_computer => site.as_ref().is_some_and(Site::is_on_this_computer),
        mine, others, may_change_site, ai_may_publish => site::ai_may_publish().await?,
    };
    visit.page("connections", data).await
}

#[derive(Debug)]
#[laravel::input]
pub struct Publishing {
    allowed: Option<String>,
}

/// Whether AI tools may publish on this site at all.
async fn let_ai_publish(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let form: Publishing = visit.request.parse()?;
    let yes = form.allowed.is_some();
    // Turning it off only closes a door.
    if yes && !visit.is_fresh().await? {
        return confirm_first(CONNECTIONS);
    }
    match site::let_ai_publish(visit.by(person.id), yes).await {
        Ok(()) => {
            visit.say(if yes { "ai-publishing-on" } else { "ai-publishing-off" })?;
            go(CONNECTIONS)
        }
        Err(error) if matches!(error.downcast_ref(), Some(Error::NotAllowed(_))) => {
            visit.refused_to(Place::Settings).await
        }
        Err(error) => Err(error),
    }
}

/// The version, and whether the site tells us that it's there (record 0008, Decision 17).
async fn version(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if !person.access.has(MANAGE_OPTIONS) {
        return visit.refused().await;
    }
    let state = contact::state().await?;
    let data = data! {
        version => contact::VERSION, newer => laravel::resolve::<Updates>().await?.newer().await?,
        offers_contact => contact::is_offered(), contact => state.allowed, number => state.number,
    };
    visit.page("version", data).await
}

async fn let_contact(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let form: Counted = visit.request.parse()?;
    let yes = form.contact.is_some();
    match contact::choose(visit.by(person.id), yes).await {
        Ok(()) => {
            visit.say(if yes { "contact-on" } else { "contact-off" })?;
            go(VERSION)
        }
        Err(error) if matches!(error.downcast_ref(), Some(Error::NotAllowed(_))) => {
            visit.refused_to(Place::Settings).await
        }
        Err(error) => Err(error),
    }
}

#[derive(Debug)]
#[laravel::input]
pub struct Counted {
    contact: Option<String>,
}

/// One of the person's own connections.
async fn own(person: &Person, id: Uuid) -> laravel::Result<Option<Connection>> {
    let connection = connections::get(id).await?;
    Ok(connection.filter(|connection| connection.person_id == person.id))
}

async fn show(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let Some(connection) = own(person, id).await? else {
        return visit.missing().await;
    };
    let data = data! {
        it => row(&visit, &connection, None)?, tool => connection.tool,
        rights => switches(connection.may()), can => switches(can_give(person, connection.door()).await?), for_api => connection.is_for_api,
        may_change_site => person.access.has(MANAGE_OPTIONS),
    };
    visit.page("connection", data).await
}

async fn change(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if !visit.is_fresh().await? {
        return confirm_first(&page_of(id));
    }
    let form: Rights = visit.request.parse()?;
    let Some(connection) = connections::get(id).await? else {
        return visit.missing().await;
    };
    let may = form.given(can_give(person, connection.door()).await?);
    if connections::change(visit.by(person.id), id, may).await? {
        visit.say("saved")?;
        go(&page_of(id))
    } else {
        visit.missing().await
    }
}

async fn renew(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if !visit.is_fresh().await? {
        return confirm_first(&page_of(id));
    }
    if connections::renew(visit.by(person.id), id).await? {
        visit.say("connection-renewed")?;
        go(&page_of(id))
    } else {
        visit.missing().await
    }
}

/// It needs no fresh check, because it only closes a door.
async fn end(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let tool = connections::get(id).await?.map(|connection| connection.tool);
    match connections::end(visit.by(person.id), id).await {
        Ok(true) => visit.say_with(
            "disconnected",
            &FluentArgs::from_iter([("tool", tool.unwrap_or_default())]),
        )?,
        // It was over already, which is what they wanted.
        Ok(false) => visit.warn("connection-not-there")?,
        Err(error) if matches!(error.downcast_ref(), Some(Error::NotAllowed(_))) => {
            return visit.refused_to(Place::Connections).await;
        }
        Err(error) => return Err(error),
    }
    go(CONNECTIONS)
}
