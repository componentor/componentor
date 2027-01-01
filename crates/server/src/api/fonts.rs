//! The site's own fonts over the API (record 0005, decision 42). They are a part of the design, and only their files need more.

use std::sync::Arc;

use componentor_core::access::Caller;
use componentor_core::operations::{Designs, FontRemoved};
use componentor_core::ports::Storage;
use componentor_core::{Error, Result};
use laravel::axum::body::Body;
use laravel::axum::extract::Request as RawRequest;
use laravel::prelude::*;
use serde_json::{Value as Json, json};

use super::answer;
use super::callers::Callers;
use super::endpoints::{Endpoint, OnFonts};
use super::host::ServerHost;
use super::icons::places;
use super::perform::Asked;
use super::pictures::{Asker, is_file, length_of, not_a_file, refused};
use crate::fonts::{self, About, Brought, MAX_BYTES, Refused};
use crate::limits::{self, Counted};
use crate::media::{self, Sent, Uploads, Whose, Wrong};

pub(super) async fn perform<S: Storage>(
    storage: &S,
    host: &ServerHost,
    caller: &Caller,
    wanted: OnFonts,
    asked: &Asked,
) -> Result<Json> {
    let designs = Designs::new(storage, host);
    let font = asked.subject.as_str();
    Ok(match wanted {
        OnFonts::List => json!({ "fonts": designs.get(caller).await?.design.fonts().view() }),
        OnFonts::Uses => media::uses(&designs.font_uses(caller, font).await?),
        OnFonts::Delete => {
            let also_used = match asked.query.get("also_used").map(String::as_str) {
                None => false,
                Some("true") => true,
                Some(_) => return Err(Error::Invalid("`also_used` must be `true`, or left out".into())),
            };
            let file = asked.query.get("file").map(String::as_str);
            match designs.remove_font(caller, font, file, also_used).await? {
                FontRemoved::Gone(view) => {
                    media::delete_files();
                    view.to_json()
                }
                FontRemoved::IsUsed(uses) => {
                    return Err(Error::Invalid(format!(
                        "it's used {}. Send `also_used=true` to delete it all the same. Then those places get the usual font",
                        places(&uses)
                    )));
                }
            }
        }
        OnFonts::Add => return Err(Error::Invalid("this is about a file, and not about JSON".into())),
    })
}

/// Receive a font. What can be refused without it is refused before it's looked at.
pub(super) async fn receive(
    endpoint: &'static Endpoint,
    callers: &dyn Callers,
    host: &ServerHost,
    uploads: &Arc<Uploads>,
    request: RawRequest,
) -> laravel::Result<Response> {
    let (parts, body) = request.into_parts();
    let request = Request::from_http(RawRequest::from_parts(parts, Body::empty()));
    let Some(caller) = callers.caller(&request).await? else {
        // Nothing is read for somebody that we don't know.
        return Ok(answer::signed_out());
    };
    let sent = Sent::new(body);
    if !is_file(&request, "font/") {
        sent.read_away(MAX_BYTES as u64).await;
        return Ok(not_a_file());
    }
    let asker = Asker::of(caller, &request).await?;
    match take(endpoint, host, uploads, &asker.caller, &request, &sent).await {
        Ok(brought) => Ok(answer::respond(StatusCode::CREATED, Some(&added(&brought)))),
        Err(wrong) => {
            if !matches!(wrong, Wrong::Broken) {
                sent.read_away(MAX_BYTES as u64).await;
            }
            refused(endpoint, &wrong, &asker).await
        }
    }
}

async fn take(
    endpoint: &Endpoint,
    host: &ServerHost,
    uploads: &Arc<Uploads>,
    caller: &Caller,
    request: &Request,
    sent: &Sent,
) -> std::result::Result<Brought, Wrong> {
    // It counts as a call, but doesn't take a turn from the calls of the editor while it arrives.
    if let Err(too_many) = limits::enter(caller).await? {
        let wait = too_many.wait.as_secs();
        return Err(Error::TooMuch { wait }.into());
    }
    let asked = Asked::read(endpoint, request)?;
    let storage = Counted::new();
    fonts::may_bring(&storage, host, caller).await?;
    if length_of(request).is_some_and(|length| length > MAX_BYTES as u64) {
        return Err(Wrong::Font(Refused::TooLarge));
    }
    let _place = uploads.place(Whose::of(caller), 1).ok_or(Wrong::NoPlace)?;
    let file = fonts::collect(sent.pieces()).await?;
    let get = |name: &str| asked.query.get(name).cloned();
    let about = About {
        file: get("file").unwrap_or_default(),
        name: get("name"),
        like: get("like"),
    };
    fonts::bring(&storage, host, caller, about, file).await
}

fn added(brought: &Brought) -> Json {
    json!({ "font": brought.font, "design": brought.view.to_json() })
}
