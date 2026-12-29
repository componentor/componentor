//! What the site says to search engines, as a whole (record 0016). What one page says is where it's written.

use componentor_core::Error;
use componentor_core::access::Action;
use componentor_core::content::language;
use componentor_core::content::search::MOST;
use componentor_core::operations::{SearchEngines, SearchView};
use laravel::config::config;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::{Map, Value as Json, json};

use super::super::content::{Desk, caller, no, say_no, sent, value};
use super::super::visit::{Visit, go};
use crate::api::ServerHost;
use crate::http::handlers::visitors::{self, Told};

pub const SEARCH: &str = "/dashboard/settings/search";

/// The description in one language.
#[derive(Debug, Serialize)]
struct Described {
    tag: String,
    name: String,
    text: String,
    /// The front page in it, without `https://`.
    address: String,
    /// How visitors and search engines get the front page in it, with this text.
    told: Told,
}

pub async fn show(host: Inject<ServerHost>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let view = match SearchEngines::new(desk.storage(), desk.host())
        .get(&caller(person))
        .await
    {
        Ok(view) => view,
        Err(error) => return no(&visit, error, "/dashboard").await,
    };
    if !view.allowed.contains(&Action::ChangeSearchEngines) {
        return visit.refused().await;
    }
    page(&visit, &desk, &view, None).await
}

/// The page. `typed` is what somebody filled in and couldn't save, with what was wrong.
async fn page(
    visit: &Visit,
    desk: &Desk,
    view: &SearchView,
    typed: Option<(&[(String, String)], String)>,
) -> laravel::Result<Response> {
    let whole = config().app.url.trim_end_matches('/').to_owned();
    let host = whole.split_once("://").map_or(whole.as_str(), |(_, host)| host);
    let main = language::main(desk.storage()).await?;
    let mut described = Vec::new();
    for one in language::list(desk.storage()).await? {
        let is_main = one.tag == main;
        if !one.visible && !is_main {
            continue;
        }
        let stored = view.settings.description(&one.tag);
        let text = typed
            .as_ref()
            .and_then(|(sent, _)| value(sent, &format!("description:{}", one.tag)));
        let address = if is_main {
            host.to_owned()
        } else {
            format!("{host}/{}", one.path)
        };
        described.push((one, text.unwrap_or(stored), address));
    }
    let texts: Vec<_> = described
        .iter()
        .map(|(one, text, _)| (one.tag.clone(), text.trim()))
        .collect();
    let told = visitors::fronts_told(desk.elements().clone(), &texts).await?;
    let languages: Vec<_> = described
        .into_iter()
        .zip(told)
        .map(|((one, text, address), told)| Described {
            tag: one.tag.to_string(),
            name: one.name,
            text: text.to_owned(),
            address,
            told,
        })
        .collect();
    let hidden = match &typed {
        Some((sent, _)) => value(sent, "hidden").is_some(),
        None => view.settings.hidden,
    };
    let data = data! {
        version => view.version, hidden, is_hidden => view.settings.hidden, languages, most => MOST,
        problem => typed.map(|(_, problem)| problem),
        lists => [("sitemap.xml", "search-sitemap"), ("llms.txt", "search-llms"), ("robots.txt", "search-robots")],
    };
    visit.page("search", data).await
}

pub async fn change(host: Inject<ServerHost>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let sent = sent(&visit.request);
    let seen = value(&sent, "version").and_then(|version| version.parse().ok());
    let Some(seen) = seen else {
        return visit.missing().await;
    };
    let mut descriptions = Map::new();
    for (name, text) in &sent {
        if let Some(tag) = name.strip_prefix("description:") {
            descriptions.insert(tag.to_owned(), Json::from(text.as_str()));
        }
    }
    let changes = json!({ "hidden": value(&sent, "hidden").is_some(), "descriptions": descriptions });
    let engines = SearchEngines::new(desk.storage(), desk.host());
    match engines.change(&caller(person), seen, &changes).await {
        Ok(_) => {
            visit.say("saved")?;
            go(SEARCH)
        }
        // What somebody typed comes back, beside what the others see now.
        Err(error @ (Error::ReadAgain(_) | Error::Invalid(_))) => {
            let problem = say_no(&visit, &error).await?.unwrap_or_default();
            let view = engines.get(&caller(person)).await?;
            page(&visit, &desk, &view, Some((&sent, problem))).await
        }
        Err(error) => no(&visit, error, SEARCH).await,
    }
}
