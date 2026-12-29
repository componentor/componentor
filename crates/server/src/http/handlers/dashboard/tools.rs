//! Where an open page asks for the tools that it offers to an AI in the browser, and calls them (record 0005, decision 39a).
//! Which tools there are and what they do is all in [`mcp`](crate::mcp).
//!
//! It counts as the person who is signed in, so it's only for our own pages, and only while the same person is signed in there.

use componentor_accounts::http::is_from_our_pages;
use laravel::prelude::*;
use serde_json::{Value as Json, json};

use super::visit::Visit;
use crate::api::{ServerHost, answer};
use crate::changes::id;
use crate::connections::addresses::Site;
use crate::mcp::page::{self, Call, Came, Screen};
use crate::people::Person;

/// Where the tools are.
const TOOLS: &str = "/dashboard/tools";

pub fn routes(route: &mut Router) {
    route.get(TOOLS, list);
    route.post(&format!("{TOOLS}/{{name}}"), call);
}

fn say(status: StatusCode, json: &Json) -> Response {
    (status, [("cache-control", "no-store")], Json(json.clone())).into_response()
}

fn wrong(status: StatusCode, code: &str, message: &str) -> Response {
    say(status, &json!({ "error": { "code": code, "message": message } }))
}

/// Who asks, or why nobody gets an answer.
async fn who(session: Session, request: Request) -> laravel::Result<Result<(Visit, Person), Response>> {
    if !is_from_our_pages(&request) {
        return Ok(Err(StatusCode::FORBIDDEN.into_response()));
    }
    let visit = Visit::begin(session, request).await?;
    let Some(person) = visit.person.clone() else {
        return Ok(Err(wrong(
            StatusCode::UNAUTHORIZED,
            "signed_out",
            "nobody is signed in here any more",
        )));
    };
    // The page can be older than who is signed in now. Nothing it asks for is done in another name.
    if visit.request.header("x-person") != Some(id(person.id).to_string().as_str()) {
        let says = "somebody else is signed in now, and nothing was done";
        return Ok(Err(wrong(StatusCode::CONFLICT, "other_person", says)));
    }
    Ok(Ok((visit, person)))
}

#[derive(Debug)]
#[laravel::query]
struct Asked {
    /// Which kind of page it is.
    on: String,
    /// The entry that is open on it.
    entry: Option<String>,
}

async fn list(host: Inject<ServerHost>, session: Session, request: Request) -> laravel::Result<Response> {
    let (visit, person) = match who(session, request).await? {
        Ok(who) => who,
        Err(response) => return Ok(response),
    };
    let asked = visit.request.query::<Asked>().await?;
    let screen = Screen::ALL.into_iter().find(|screen| screen.name() == asked.on);
    let entry = asked.entry.map(|entry| entry.parse()).transpose();
    let (Some(screen), Ok(entry)) = (screen, entry) else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };
    let tools = page::offered(&host, &person, screen, entry).await?;
    Ok(say(StatusCode::OK, &json!({ "tools": tools })))
}

async fn call(Params(name): Params<String>, session: Session, request: Request) -> laravel::Result<Response> {
    let (visit, person) = match who(session, request).await? {
        Ok(who) => who,
        Err(response) => return Ok(response),
    };
    if !answer::is_json(&visit.request) {
        return Ok(wrong(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "not_json",
            "send `content-type: application/json`",
        ));
    }
    // The bytes as they were sent: the framework trims texts, and a space at the end can be meant.
    let body = visit.request.content().map(|body| &body[..]).unwrap_or_default();
    let Ok(mut body) = serde_json::from_slice::<Json>(body) else {
        return Ok(wrong(StatusCode::UNPROCESSABLE_ENTITY, "invalid", "this isn't JSON"));
    };
    let call = Call {
        is_agreed: body["agreed"] == true,
        is_open: body["open"] == true,
        arguments: body.get_mut("arguments").map(Json::take).unwrap_or_default(),
    };
    Ok(match page::call(&person, visit.language, &name, call).await? {
        Came::Unknown => wrong(StatusCode::NOT_FOUND, "not_found", "there is no such tool here"),
        Came::Is(json) => say(StatusCode::OK, &json),
        Came::TooMany(too_many) => {
            let wait = too_many.wait.as_secs();
            let says = format!("too many calls. Wait {wait} seconds");
            wrong(StatusCode::TOO_MANY_REQUESTS, "too_much", &says).with_header("retry-after", wait.to_string())
        }
    })
}

/// What a page needs to offer tools: which kind of page it is. None for a page that has none, and where the browser wouldn't
/// offer them anyway, because the site has no address of its own with HTTPS.
pub fn on_page(template: &str) -> Option<&'static str> {
    Site::current()?;
    Screen::of_page(template).map(Screen::name)
}
