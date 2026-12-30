//! The MCP server at `/mcp`: what a connected AI tool can do with this site (record 0006, Decisions 12 to 16
//! and 21).
//!
//! It holds no rules of its own. Each tool goes to one of the core's shared
//! [operations](componentor_core::operations), as the API and the dashboard do, and the core refuses what the
//! person or their connection may not do.
//!
//! | Module | What it does |
//! |---|---|
//! | `protocol` | the envelopes of MCP, in two versions: 2026-07-28 and 2025-11-25 |
//! | `tools` | the list of tools, and what each does |
//! | `building` | the tools for building a page (record 0005, build step 5) |
//! | `page` | the same tools for an AI in the browser, in an open page of the dashboard (record 0005, decision 39a) |
//! | `plugins` | the tools of plugins, for a connected AI |
//! | `pictures` | the tools for pictures, and the addresses that take a file (record 0009, build step 4) |
//! | `types` | the tools for content types, and for what a field can point at (record 0015) |
//! | `schemas` | what goes into the tools |
//! | `using` | who uses a tool: a connected one, or one in the browser of who is signed in |
//!
//! Every request carries its token and stands alone. There are no sessions, and nothing is kept in memory.

mod building;
mod icons;
mod menus;
pub mod page;
mod pictures;
#[cfg(unix)]
mod plugins;
mod protocol;
mod schemas;
mod tools;
mod types;
mod using;

use std::sync::Arc;

use componentor_accounts::rate_limits::{self, TooMany, Who};
use componentor_core::operations::Host as _;
use laravel::http::StatusCode;
use laravel::http::middleware::{LimitBody, Timeout};
use laravel::prelude::*;
use serde_json::{Value as Json, json};

use crate::api::ServerHost;
use crate::connections::addresses::{MCP, Site};
use crate::connections::{self, Connection, limits};
use crate::media::Uploads;
use crate::outside::Outside;
use protocol::{Answer, Asked, code};
pub use tools::TOOLS;
use using::Using;
pub use using::{IN_THE_BROWSER, in_the_browser_of};

/// The same as for the API: a page takes 2 MiB at most, and what is around it a little more.
const LARGEST_BODY: usize = 4 * 1024 * 1024;

/// For how many minutes a call may take. Nearly all are done at once, but a picture from the web can wait behind others.
const PATIENCE: i64 = 5;

/// The one permission there is. What a tool may do is chosen by a person, on the page where they connect it.
pub const SCOPE: &str = "site";

/// What the tools need of this copy of the server.
struct Server {
    host: Arc<ServerHost>,
    uploads: Arc<Uploads>,
    outside: Arc<Outside>,
}

pub fn routes(route: &mut Router) {
    route
        .post(MCP, answer)
        .middleware((LimitBody::bytes(LARGEST_BODY), Timeout::after(PATIENCE.minutes())));
    route.get(MCP, only_post);
    route.delete(MCP, only_post);
    pictures::routes(route);
}

/// There is nothing to read here: no streams, and no sessions to end.
async fn only_post() -> Response {
    let says = "This is the address to paste into an AI tool. It only takes POST.\n";
    (StatusCode::METHOD_NOT_ALLOWED, [("allow", "POST")], says).into_response()
}

async fn answer(
    host: Inject<ServerHost>,
    uploads: Inject<Uploads>,
    outside: Inject<Outside>,
    request: Request,
) -> laravel::Result<Response> {
    let server = Server {
        host: host.into(),
        uploads: uploads.into(),
        outside: outside.into(),
    };
    let Some(site) = Site::current() else {
        let says = "AI tools can connect only when APP_URL starts with https:// or leads to this computer";
        return Ok(refuse(StatusCode::NOT_FOUND, code::REFUSED, says));
    };
    if !site.is_asked_by(&request) {
        let says = "this isn't the address of the site, or a page of another site asks. APP_URL says what the \
                    address is, and a proxy must pass it on as Host";
        return Ok(refuse(StatusCode::FORBIDDEN, code::REFUSED, says));
    }
    // Who is calling comes before anything in the request is looked at.
    let connection = match request.bearer_token() {
        Some(token) => connections::with_token(token).await?,
        None => None,
    };
    let Some(connection) = connection else {
        return Ok(sign_in_first(&site, request.header("authorization").is_some()));
    };
    if !is_json(&request) {
        let says = "send `Content-Type: application/json`";
        return Ok(refuse(StatusCode::UNSUPPORTED_MEDIA_TYPE, code::INVALID_REQUEST, says));
    }
    if let Err(too_many) = rate_limits::attempt(limits::CALL, Who::Person(connection.id)).await? {
        return Ok(slow_down(too_many));
    }
    let _turns = match crate::limits::enter(&connection.caller()).await? {
        Ok(turns) => turns,
        Err(too_many) => return Ok(slow_down(too_many)),
    };
    connections::note_use(&connection);
    let answer = match Asked::read(&request) {
        Ok(asked) => match dispatch(&server, &site, &connection, &asked).await {
            Ok(Some(answer)) => asked.envelope(answer),
            Ok(None) => return Ok((StatusCode::ACCEPTED, NO_STORE).into_response()),
            Err(error) => {
                // What it was is for the log only.
                tracing::error!(%error, method = asked.method, "the MCP server failed");
                let says = "something went wrong on the server. Nothing was changed";
                asked.envelope(Answer::Error(code::INTERNAL, says.into()))
            }
        },
        Err(refused) => refused,
    };
    Ok(respond(answer))
}

/// `None` for a notification, which gets no answer.
async fn dispatch(
    server: &Server,
    site: &Site,
    connection: &Connection,
    asked: &Asked,
) -> laravel::Result<Option<Answer>> {
    if asked.is_notification() {
        return Ok(None);
    }
    Ok(Some(match asked.method.as_str() {
        "server/discover" if asked.is_modern() => Answer::Result(protocol::discover(&crate::site::title().await?)),
        "initialize" if !asked.is_modern() => Answer::Result(protocol::initialize(&crate::site::title().await?)),
        "ping" if !asked.is_modern() => Answer::Result(json!({})),
        "tools/list" => match asked.params.get("cursor") {
            None | Some(Json::Null) => {
                let mut all = tools::described(&server.host.elements());
                #[cfg(unix)]
                all.extend(plugins::described(&Using::over(connection)).await?);
                Answer::Result(protocol::tools(asked, &all))
            }
            Some(_) => Answer::Error(code::INVALID_PARAMS, "there is only one page of tools".into()),
        },
        "tools/call" => {
            let name = asked.params.get("name").and_then(Json::as_str).unwrap_or_default();
            let Some(tool) = TOOLS.iter().find(|tool| tool.name == name) else {
                #[cfg(unix)]
                if let Some(answer) =
                    plugins::call(&Using::over(connection), name, asked.params.get("arguments")).await?
                {
                    return Ok(Some(Answer::Result(answer)));
                }
                return Ok(Some(Answer::Error(code::INVALID_PARAMS, unknown(name))));
            };
            Answer::Result(
                tools::call(
                    server,
                    site,
                    &Using::over(connection),
                    tool,
                    asked.params.get("arguments"),
                )
                .await?,
            )
        }
        _ => Answer::Error(code::METHOD_NOT_FOUND, "this server only has tools".into()),
    }))
}

fn unknown(name: &str) -> String {
    let names: Vec<_> = TOOLS.iter().map(|tool| tool.name).collect();
    let name: String = name.chars().take(60).collect();
    format!("there is no tool {name:?}. The tools are {}", names.join(", "))
}

/// The answer that makes a tool send its person here to sign in (RFC 6750 and RFC 9728).
fn sign_in_first(site: &Site, had_a_token: bool) -> Response {
    let mut challenge = format!(
        "Bearer resource_metadata=\"{}\", scope=\"{SCOPE}\"",
        site.resource_metadata()
    );
    if had_a_token {
        challenge.push_str(", error=\"invalid_token\", error_description=\"the token has expired or was taken back\"");
    }
    let says = "sign in first";
    refuse(StatusCode::UNAUTHORIZED, code::REFUSED, says).with_header("www-authenticate", challenge)
}

fn is_json(request: &Request) -> bool {
    let ty = request.header("content-type").unwrap_or_default();
    let ty = ty.split(';').next().unwrap_or_default().trim();
    ty.eq_ignore_ascii_case("application/json")
}

const NO_STORE: [(&str, &str); 1] = [("cache-control", "no-store")];

fn refuse(status: StatusCode, code: i64, says: &str) -> Response {
    respond((status, protocol::error(&Json::Null, code, says, None)))
}

fn slow_down(too_many: TooMany) -> Response {
    let wait = too_many.wait.as_secs().to_string();
    let says = format!("too many calls. Wait {wait} seconds");
    refuse(StatusCode::TOO_MANY_REQUESTS, code::REFUSED, &says).with_header("retry-after", wait)
}

fn respond((status, json): (StatusCode, Json)) -> Response {
    (status, NO_STORE, Json(json)).into_response()
}
