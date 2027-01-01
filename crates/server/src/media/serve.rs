//! Copies for visitors, and what only those who work here can get.
//!
//! What a stranger sent is never shown as it came. A copy was written by us, and its type is the one that we wrote.
//! The original is only ever a download, of a type that no browser opens.

use componentor_core::access::Caller;
use componentor_core::content::media::CopyKind;
use componentor_core::files::FilePath;
use componentor_core::operations::Library;
use componentor_core::{Error, Id, Result, visitors};
use componentor_pictures::svg;
use componentor_store_laravel::LaravelStore;
use laravel::axum::body::Body;
use laravel::prelude::*;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};

use crate::api::ServerHost;
use crate::files::FilesOn;
use crate::limits::Counted;

/// Nothing runs and nothing is fetched, for whoever opens the address on its own.
const NOTHING: &str = "default-src 'none'; sandbox";
/// Its address changes when its content does.
const FOR_GOOD: &str = "public, max-age=31536000, immutable";
const NOT_KEPT: &str = "private, no-store";

/// A copy that visitors can get. `None` when there's no such copy, whatever the reason.
///
/// # Errors
///
/// When the database or the storage for files fails.
pub async fn visit(request: &Request, key: &str, name: &str) -> laravel::Result<Option<Response>> {
    let (copy, path) = match visitors::picture(&LaravelStore::new(), key, name).await {
        Ok(found) => found,
        Err(Error::NotFound) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    // Weak, because compression changes the bytes of a drawing.
    let tag = format!("W/\"{name}\"");
    let has_it = request
        .header("if-none-match")
        .is_some_and(|tags| tags.split(',').any(|known| known.trim() == tag));
    if copy.kind == CopyKind::Film {
        return film(&path).map(Some);
    }
    let response = if has_it {
        let headers = headers(copy.kind, FOR_GOOD);
        headers
            .into_iter()
            .fold(StatusCode::NOT_MODIFIED.into_response(), |response, (name, value)| {
                response.with_header(name, value)
            })
    } else {
        match send(&path, &headers(copy.kind, FOR_GOOD)).await {
            Ok(response) => response,
            // Somebody deleted it a moment ago.
            Err(Error::NotFound) => return Ok(None),
            Err(error) => return Err(error.into()),
        }
    };
    Ok(Some(response.with_header("etag", tag)))
}

/// A video, or the part of it that a browser asks for: some play none that comes only as a whole.
fn film(path: &FilePath) -> laravel::Result<Response> {
    let film = FilesOn::chosen()?.show(path)?.content_type(CopyKind::Film.mime());
    let film = film.into_response().with_header("cache-control", FOR_GOOD);
    Ok(film.with_header("x-content-type-options", "nosniff"))
}

fn headers(kind: CopyKind, cache: &'static str) -> [(&'static str, &'static str); 4] {
    let [policy, ty, exactly] = svg::HEADERS;
    match kind {
        CopyKind::Drawing => [policy, ty, exactly, ("cache-control", cache)],
        _ => [
            ("content-security-policy", NOTHING),
            ("content-type", kind.mime()),
            exactly,
            ("cache-control", cache),
        ],
    }
}

/// A file, piece by piece.
async fn send(path: &FilePath, headers: &[(&'static str, &'static str)]) -> Result<Response> {
    let failed = |error: laravel::Error| Error::Port {
        port: "files",
        message: format!("{error:#}"),
    };
    let file = FilesOn::chosen().map_err(failed)?.open(path).await?;
    let mut response = Body::from_stream(file.stream).into_response();
    response = response.with_header("content-length", file.metadata.size.to_string());
    Ok(headers
        .iter()
        .fold(response, |response, (name, value)| response.with_header(*name, *value)))
}

/// A copy for someone who may see the library, also of a picture in the trash and of an earlier file.
///
/// # Errors
///
/// Says why they can't have it.
pub async fn copy(
    storage: &Counted,
    host: &ServerHost,
    caller: &Caller,
    id: Id,
    earlier: Option<Id>,
    name: &str,
) -> Result<Response> {
    let (kind, path) = Library::new(storage, host).copy(caller, id, earlier, name).await?;
    send(&path, &headers(kind, NOT_KEPT)).await
}

/// The original, as it was uploaded.
///
/// # Errors
///
/// Says why they can't have it.
pub async fn original(
    storage: &Counted,
    host: &ServerHost,
    caller: &Caller,
    id: Id,
    earlier: Option<Id>,
) -> Result<Response> {
    let (name, path) = Library::new(storage, host).original(caller, id, earlier).await?;
    let headers = [
        ("content-security-policy", NOTHING),
        ("content-type", "application/octet-stream"),
        ("x-content-type-options", "nosniff"),
        ("cache-control", NOT_KEPT),
    ];
    let response = send(&path, &headers).await?;
    Ok(response.with_header("content-disposition", saved_as(&name)))
}

/// The header that saves a file under `name`. Old programs get it without the letters that they may not understand.
fn saved_as(name: &str) -> String {
    let plain: String = name
        .chars()
        .map(|letter| {
            if letter.is_ascii_alphanumeric() || matches!(letter, '.' | '-' | ' ') {
                letter
            } else {
                '_'
            }
        })
        .collect();
    let exactly = utf8_percent_encode(name, NON_ALPHANUMERIC);
    format!("attachment; filename=\"{plain}\"; filename*=UTF-8''{exactly}")
}

#[cfg(test)]
mod tests {
    use super::saved_as;

    #[test]
    fn a_name_cannot_become_anything_but_a_name() {
        assert_eq!(
            saved_as("Brød\"; x=\r\n.jpg"),
            "attachment; filename=\"Br_d__ x___.jpg\"; filename*=UTF-8''Br%C3%B8d%22%3B%20x%3D%0D%0A%2Ejpg"
        );
    }
}
