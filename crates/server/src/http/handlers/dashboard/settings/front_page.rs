//! What the front page shows (record 0017). The same choice is where pages are listed and built.

use componentor_core::access::Action;
use componentor_core::content::PostStatus;
use componentor_core::operations::FrontPages;
use laravel::prelude::*;
use serde::Serialize;

use super::super::content::{Desk, caller, front, no, sent, value};
use super::super::visit::{Visit, go};
use crate::api::ServerHost;
use crate::http::handlers::visitors::encoded;

pub const FRONT_PAGE: &str = "/dashboard/settings/front-page";

/// What visitors get in one language.
#[derive(Debug, Serialize)]
struct Shown {
    name: String,
    tag: String,
    link: String,
    address: String,
    /// The page. `None` for the newest posts.
    title: Option<String>,
    /// Where the newest posts are, when it's a page.
    posts: Option<(String, String)>,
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
    let pages = FrontPages::new(desk.storage(), desk.host());
    let me = caller(person);
    let view = match pages.get(&me).await {
        Ok(view) => view,
        Err(error) => return no(&visit, error, "/dashboard").await,
    };
    if !view.allowed.contains(&Action::ChangeFrontPage) {
        return visit.refused().await;
    }
    let mut choices: Vec<_> = pages.choices(&me).await?;
    let chosen = view.page.as_ref();
    let waits = chosen.is_some_and(|page| page.status != PostStatus::Publish);
    if let Some(page) = chosen.filter(|page| {
        choices
            .iter()
            .all(|one| one.translation_group != page.translation_group)
    }) {
        choices.insert(0, page.clone());
    }
    let choices: Vec<_> = choices
        .iter()
        .map(|page| {
            data! {
                id => page.id.to_string(), title => page.title, is_published => page.status == PostStatus::Publish,
                is_chosen => chosen.is_some_and(|chosen| chosen.translation_group == page.translation_group),
            }
        })
        .collect();
    let languages = componentor_core::content::language::list(desk.storage()).await?;
    let shown = view.languages.iter().map(|one| Shown {
        name: languages
            .iter()
            .find(|language| language.tag == one.language)
            .map(|language| language.name.clone())
            .unwrap_or_default(),
        tag: one.language.to_string(),
        link: encoded(&one.address),
        address: front::address(&one.address),
        title: one.page.as_ref().map(|page| page.title.clone()),
        posts: one
            .page
            .as_ref()
            .map(|_| (encoded(&one.posts), front::address(&one.posts))),
    });
    let data = data! {
        version => view.version, choices, is_page => chosen.is_some(), waits, shown => shown.collect::<Vec<_>>(),
    };
    visit.page("front-page", data).await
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
    let Some(seen) = value(&sent, "version").and_then(|version| version.parse::<u64>().ok()) else {
        return visit.missing().await;
    };
    let page = match value(&sent, "shows") {
        Some("posts") => None,
        Some("page") => match value(&sent, "page").and_then(|page| page.parse().ok()) {
            Some(page) => Some(page),
            None => {
                visit.warn("front-page-choose")?;
                return go(FRONT_PAGE);
            }
        },
        _ => return visit.missing().await,
    };
    if let Some(page) = page
        && value(&sent, "sure").is_none()
    {
        let front = front::replacing(&desk, person, page).await?;
        if !front.is_empty() {
            let (version, page) = (seen.to_string(), page.to_string());
            let fields = vec![
                ("version", version.as_str()),
                ("shows", "page"),
                ("page", page.as_str()),
                ("sure", "yes"),
            ];
            let asked = front::Asked {
                action: "front-page",
                to: FRONT_PAGE,
                fields,
                back: FRONT_PAGE,
            };
            return front::ask(&visit, front, asked).await;
        }
    }
    let pages = FrontPages::new(desk.storage(), desk.host());
    match pages.change(&caller(person), seen, page).await {
        Ok(view) => {
            visit.say(front::chose(&view, page))?;
            go(FRONT_PAGE)
        }
        Err(error) => no(&visit, error, FRONT_PAGE).await,
    }
}
