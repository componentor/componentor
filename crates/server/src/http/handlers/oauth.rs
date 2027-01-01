//! Signing in to the site from an AI tool: OAuth 2.1, as MCP asks for it (record 0006, Decision 21). What it all
//! means is in [`crate::connections`]. Here it's read from requests and written as answers.
//!
//! The person decides in the dashboard (`dashboard::connect`). Everything else here is between programs, has no
//! session, and isn't for other sites' pages.

use std::collections::BTreeMap;

use componentor_accounts::http::with_session;
use componentor_accounts::rate_limits::{self, TooMany};
use laravel::http::StatusCode;
use laravel::http::middleware::LimitBody;
use laravel::prelude::*;
use serde_json::{Value as Json, json};

use super::dashboard::connect;
use crate::connections::addresses::{
    API, AUTHORIZE, Door, MCP, REGISTER, RESOURCE_METADATA, REVOKE, SCOPE, SERVER_METADATA, Site, TOKEN,
};
use crate::connections::clients::{self, Registered};
use crate::connections::tokens::{self, Exchange, Tokens};
use crate::connections::{limits, requests};
use crate::site;

/// Nothing that comes here is longer.
const LARGEST_BODY: usize = 16 * 1024;

pub fn routes(route: &mut Router) {
    for (path, door) in [("", Door::Mcp), (MCP, Door::Mcp), (API, Door::Api)] {
        route.get(&format!("{RESOURCE_METADATA}{path}"), move || about_resource(door));
    }
    route.get(SERVER_METADATA, about_server);
    for (path, post) in [(TOKEN, Post::Token), (REVOKE, Post::Revoke), (REGISTER, Post::Register)] {
        let handler = move |request: Request| async move {
            match post {
                Post::Token => token(&request).await,
                Post::Revoke => revoke(&request).await,
                Post::Register => register(&request).await,
            }
        };
        route.post(path, handler).middleware(LimitBody::bytes(LARGEST_BODY));
    }
    route.middleware(with_session()).group(|route| {
        route.get(AUTHORIZE, authorize);
    });
}

#[derive(Debug, Clone, Copy)]
enum Post {
    Token,
    Revoke,
    Register,
}

/// What a program reads first, to find out who lets people in there (RFC 9728).
async fn about_resource(door: Door) -> laravel::Result<Response> {
    let Some(site) = Site::current() else {
        return Ok(nothing_here());
    };
    Ok(public(json!({
        "resource": site.address(door.path()),
        "resource_name": site::title().await?,
        "authorization_servers": [site.name()],
        "scopes_supported": [SCOPE],
        "bearer_methods_supported": ["header"],
    })))
}

/// How this site lets people in from other programs (RFC 8414).
async fn about_server() -> Response {
    let Some(site) = Site::current() else {
        return nothing_here();
    };
    public(json!({
        "issuer": site.name(),
        "authorization_endpoint": site.address(AUTHORIZE),
        "token_endpoint": site.address(TOKEN),
        "registration_endpoint": site.address(REGISTER),
        "revocation_endpoint": site.address(REVOKE),
        "scopes_supported": [SCOPE],
        "response_types_supported": ["code"],
        "response_modes_supported": ["query"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "token_endpoint_auth_methods_supported": ["none"],
        "revocation_endpoint_auth_methods_supported": ["none"],
        "code_challenge_methods_supported": ["S256"],
        "client_id_metadata_document_supported": true,
        "authorization_response_iss_parameter_supported": true,
    }))
}

/// Someone comes from a tool. What the tool asks for waits in their browser, and the dashboard takes over. The
/// address there has nothing of it.
async fn authorize(session: Session, request: Request) -> laravel::Result<Response> {
    if Site::current().is_none() {
        return connect::problem(session, request, "join-no-https").await;
    }
    if let Err(too_many) = rate_limits::attempt(limits::AUTHORIZE, request.ip()).await? {
        return connect::slow_down(session, request, too_many).await;
    }
    match requests::put(&session, request.uri().query().unwrap_or_default()) {
        Some(id) => Ok(Redirect::to(connect::page_of(id))
            .status(StatusCode::SEE_OTHER)
            .into_response()),
        None => connect::problem(session, request, "join-wrong").await,
    }
}

/// A form with everything at most once (RFC 6749, section 3.2).
fn form(request: &Request) -> Result<BTreeMap<String, String>, Response> {
    let ty = request.header("content-type").unwrap_or_default();
    let ty = ty.split(';').next().unwrap_or_default().trim();
    if !ty.eq_ignore_ascii_case("application/x-www-form-urlencoded") {
        return Err(wrong(
            "invalid_request",
            "send a form (application/x-www-form-urlencoded)",
        ));
    }
    let body = request.content().map(|body| &body[..]).unwrap_or_default();
    let mut form = BTreeMap::new();
    for (name, value) in form_urlencoded::parse(body) {
        if form.insert(name.into_owned(), value.into_owned()).is_some() {
            return Err(wrong("invalid_request", "something is there twice"));
        }
    }
    Ok(form)
}

/// Codes and refresh tokens for tokens.
async fn token(request: &Request) -> laravel::Result<Response> {
    let Some(site) = Site::current() else {
        return Ok(nothing_here());
    };
    if let Err(too_many) = rate_limits::attempt(limits::TOKEN, request.ip()).await? {
        return Ok(wait(too_many));
    }
    let form = match form(request) {
        Ok(form) => form,
        Err(response) => return Ok(response),
    };
    let get = |name: &str| form.get(name).map(String::as_str).filter(|value| !value.is_empty());
    let needed = |name: &str| get(name).ok_or_else(|| wrong("invalid_request", &format!("`{name}` must be there")));
    // The code was given out for one thing here only, so a tool gets no more than that, whatever it says. One that names
    // something elsewhere is mistaken about where it is.
    if get("resource").is_some_and(|resource| site.door(resource).is_none()) {
        return Ok(wrong("invalid_target", requests::NO_DOOR));
    }
    let given = match get("grant_type") {
        Some("authorization_code") => {
            let (code, client_id, verifier) = match (needed("code"), needed("client_id"), needed("code_verifier")) {
                (Ok(code), Ok(client_id), Ok(verifier)) => (code, client_id, verifier),
                (Err(response), ..) | (_, Err(response), _) | (.., Err(response)) => return Ok(response),
            };
            let with = Exchange {
                client_id,
                redirect_uri: get("redirect_uri"),
                verifier,
            };
            tokens::exchange(code, with).await?
        }
        Some("refresh_token") => {
            let (token, client_id) = match (needed("refresh_token"), needed("client_id")) {
                (Ok(token), Ok(client_id)) => (token, client_id),
                (Err(response), _) | (_, Err(response)) => return Ok(response),
            };
            tokens::refresh(token, client_id).await?
        }
        _ => {
            let says = "`grant_type` must be `authorization_code` or `refresh_token`";
            return Ok(wrong("unsupported_grant_type", says));
        }
    };
    Ok(match given {
        Ok(Tokens { access, refresh }) => secret(
            StatusCode::OK,
            &json!({
                "access_token": access,
                "token_type": "Bearer",
                "expires_in": limits::ACCESS_FOR.as_secs(),
                "refresh_token": refresh,
                "scope": SCOPE,
            }),
        ),
        Err(_) => wrong(
            "invalid_grant",
            "it's wrong, too old, or was used before. Connect again",
        ),
    })
}

/// A tool says goodbye (RFC 7009). The answer never says whether there was such a token.
async fn revoke(request: &Request) -> laravel::Result<Response> {
    if let Err(too_many) = rate_limits::attempt(limits::TOKEN, request.ip()).await? {
        return Ok(wait(too_many));
    }
    let form = match form(request) {
        Ok(form) => form,
        Err(response) => return Ok(response),
    };
    let Some(token) = form.get("token") else {
        return Ok(wrong("invalid_request", "`token` must be there"));
    };
    tokens::revoke(token).await?;
    Ok(secret(StatusCode::OK, &json!({})))
}

/// A program without a document introduces itself (RFC 7591).
async fn register(request: &Request) -> laravel::Result<Response> {
    if Site::current().is_none() {
        return Ok(nothing_here());
    }
    let body = request.content().map(|body| &body[..]).unwrap_or_default();
    let Some(json) = serde_json::from_slice::<Json>(body).ok().filter(Json::is_object) else {
        return Ok(wrong("invalid_client_metadata", "send a JSON object"));
    };
    Ok(match clients::register(request.ip(), &json).await? {
        Registered::Done(json) => secret(StatusCode::CREATED, &json),
        Registered::No(code, says) => wrong(code, says),
        Registered::TooMany(too_many) => wait(too_many),
    })
}

fn public(json: Json) -> Response {
    ([("cache-control", "public, max-age=300")], Json(json)).into_response()
}

fn secret(status: StatusCode, json: &Json) -> Response {
    (
        status,
        [("cache-control", "no-store"), ("pragma", "no-cache")],
        Json(json.clone()),
    )
        .into_response()
}

fn wrong(code: &str, says: &str) -> Response {
    let json = json!({ "error": code, "error_description": says });
    secret(StatusCode::BAD_REQUEST, &json)
}

fn wait(TooMany { wait }: TooMany) -> Response {
    let json = json!({ "error": "temporarily_unavailable", "error_description": "too many tries. Wait a little" });
    secret(StatusCode::TOO_MANY_REQUESTS, &json).with_header("retry-after", wait.as_secs().to_string())
}

fn nothing_here() -> Response {
    let says = "AI tools can connect only when APP_URL starts with https:// or leads to this computer";
    let json = json!({ "error": "temporarily_unavailable", "error_description": says });
    secret(StatusCode::NOT_FOUND, &json)
}
