//! The library of pictures over the API. Everything but the files themselves is JSON, as in the rest of it.

use std::sync::Arc;

use componentor_core::access::Caller;
use componentor_core::content::media::PictureFormat;
use componentor_core::operations::Library;
use componentor_core::operations::library::{FindPictures, Incoming, PictureEdit};
use componentor_core::ports::Storage;
use componentor_core::{Error, Id, Result};
use laravel::axum::body::Body;
use laravel::axum::extract::Request as RawRequest;
use laravel::config::config;
use laravel::http::sse::{Event, EventStream};
use laravel::prelude::*;
use serde_json::{Value as Json, json};
use tokio::sync::watch;

use super::answer;
use super::callers::Callers;
use super::endpoints::{Endpoint, OnPictures, Operation};
use super::host::ServerHost;
use super::perform::Asked;
use crate::changes::uuid;
use crate::config::pictures::Pictures;
use crate::languages::Language;
use crate::limits::{self, Counted};
use crate::media::{self, Done, Sent, Step, Upload, Uploads, Wrong};
use crate::people;

/// How many pictures can be asked about at once.
const MOST_IDS: usize = 100;

/// Everything that is answered with JSON.
pub(super) async fn perform<S: Storage>(
    storage: &S,
    host: &ServerHost,
    caller: &Caller,
    wanted: OnPictures,
    asked: &Asked,
) -> Result<Option<Json>> {
    let library = Library::new(storage, host);
    Ok(Some(match wanted {
        OnPictures::List => media::found(&library.list(caller, &find(asked)?).await?),
        OnPictures::Space => space(&library, caller).await?,
        OnPictures::Uses => media::uses(&library.used_in(caller, &ids(asked)?).await?),
        OnPictures::Get => media::details(&library.get(caller, asked.id()?).await?),
        OnPictures::Change => {
            let (seen, edit) = edit(&asked.body)?;
            media::picture(&library.change(caller, asked.id()?, seen, &edit).await?)
        }
        OnPictures::BringBack => {
            let [earlier] = asked.members(["earlier"])?;
            let earlier = earlier.as_str().and_then(|id| id.parse().ok());
            let earlier =
                earlier.ok_or_else(|| Error::Invalid("`earlier` must be the id of an earlier file".into()))?;
            media::picture(&library.bring_back(caller, asked.id()?, earlier).await?)
        }
        OnPictures::TakeFilm => media::picture(&library.save_film(caller, asked.id()?, None, None).await?),
        OnPictures::Trash => media::picture(&library.trash(caller, asked.id()?).await?),
        OnPictures::Restore => media::picture(&library.restore(caller, asked.id()?).await?),
        OnPictures::Delete => {
            library.delete(caller, asked.id()?).await?;
            media::delete_files();
            return Ok(None);
        }
        OnPictures::EmptyTrash => {
            let emptied = library.empty_trash(caller).await?;
            media::delete_files();
            json!({ "deleted": emptied.deleted, "more": emptied.more })
        }
        OnPictures::Upload | OnPictures::Replace | OnPictures::GiveFilm | OnPictures::Original | OnPictures::Copy => {
            return Err(Error::Invalid("this is about a file, and not about JSON".into()));
        }
    }))
}

async fn space<S: Storage>(library: &Library<'_, S, ServerHost>, caller: &Caller) -> Result<Json> {
    let used = library.space_used(caller).await?;
    let counts = library.counts(caller).await?;
    let config = config();
    let settings = config.section::<Pictures>();
    Ok(json!({
        "used": used,
        "most": settings.room(),
        "largest_file": settings.largest(),
        "largest_video": settings.largest_video(),
        "formats": PictureFormat::ALL.map(PictureFormat::as_str),
        "pictures": counts.all,
        "without_description": counts.without_description,
        "in_trash": counts.trash,
    }))
}

fn yes(asked: &Asked, name: &str) -> Result<bool> {
    match asked.query.get(name).map(String::as_str) {
        None => Ok(false),
        Some("true") => Ok(true),
        Some(_) => Err(Error::Invalid(format!("`{name}` must be `true`, or left out"))),
    }
}

fn find(asked: &Asked) -> Result<FindPictures> {
    let get = |name: &str| asked.query.get(name).cloned();
    Ok(FindPictures {
        search: get("search"),
        without_description: yes(asked, "without_description")?,
        uploader: get("uploaded_by")
            .map(|id| id.parse())
            .transpose()
            .map_err(|_| Error::Invalid("`uploaded_by` must be the id of a user".into()))?,
        trash: yes(asked, "trash")?,
        limit: get("limit")
            .map(|limit| limit.parse())
            .transpose()
            .map_err(|_| Error::Invalid("`limit` must be a number".into()))?,
        after: get("after"),
        before: get("before"),
    })
}

fn ids(asked: &Asked) -> Result<Vec<Id>> {
    let says = || {
        Error::Invalid(format!(
            "`ids` must be 1 to {MOST_IDS} ids of pictures with commas between them"
        ))
    };
    let ids = asked.query.get("ids").ok_or_else(says)?;
    let ids: Vec<Id> = ids
        .split(',')
        .map(|id| id.parse().map_err(|_| says()))
        .collect::<Result<_>>()?;
    if ids.len() > MOST_IDS {
        return Err(says());
    }
    Ok(ids)
}

/// The version that the caller saw, and what to change.
pub(crate) fn edit(body: &Json) -> Result<(u64, PictureEdit)> {
    let body = body
        .as_object()
        .ok_or_else(|| Error::Invalid("send an object with `version` and what to change".into()))?;
    let (mut seen, mut edit) = (None, PictureEdit::default());
    for (name, value) in body {
        let text = || {
            let text = value.as_str().map(str::to_owned);
            text.ok_or_else(|| Error::Invalid(format!("`{name}` must be text")))
        };
        match name.as_str() {
            "version" => {
                let version = value.as_u64();
                seen = Some(version.ok_or_else(|| Error::Invalid("`version` must be a number".into()))?);
            }
            "name" => edit.name = Some(text()?),
            "description" => edit.description = Some(text()?),
            "caption" => edit.caption = Some(text()?),
            "decorative" => {
                let yes = value.as_bool();
                edit.decorative =
                    Some(yes.ok_or_else(|| Error::Invalid("`decorative` must be `true` or `false`".into()))?);
            }
            _ => {
                return Err(Error::Invalid(format!(
                    "a picture has nothing called {name:?} to change"
                )));
            }
        }
    }
    let seen = seen.ok_or_else(|| Error::Invalid("send the `version` that you looked at".into()))?;
    Ok((seen, edit))
}

/// Everything that is answered with a file.
pub(super) async fn send(
    storage: &Counted,
    host: &ServerHost,
    caller: &Caller,
    wanted: OnPictures,
    asked: &Asked,
) -> Result<Response> {
    let earlier = asked.query.get("earlier").map(|id| id.parse()).transpose();
    let earlier = earlier.map_err(|_| Error::Invalid("`earlier` must be the id of an earlier file".into()))?;
    let id = asked.id()?;
    if wanted == OnPictures::Original {
        media::original(storage, host, caller, id, earlier).await
    } else {
        media::copy(storage, host, caller, id, earlier, &asked.name).await
    }
}

/// Receive a file. What can be refused without it is refused before it's looked at.
pub(super) async fn receive(
    endpoint: &'static Endpoint,
    callers: &dyn Callers,
    host: Arc<ServerHost>,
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
    let (upload, asker) = match begin(endpoint, caller, host, uploads, &request).await? {
        Ok(begun) => begun,
        Err(response) => {
            let settings = config().section::<Pictures>().clone();
            sent.read_away(settings.largest().max(settings.largest_video())).await;
            return Ok(response);
        }
    };
    let received = match upload.receive(sent.pieces()).await {
        Ok(received) => received,
        Err(wrong) => {
            sent.read_away_for(&wrong).await;
            return refused(endpoint, &wrong, &asker).await;
        }
    };

    let wants_to_follow = request
        .header("accept")
        .is_some_and(|accept| accept.contains("text/event-stream"));
    if !wants_to_follow {
        return match received.finish(&watch::Sender::default()).await {
            Ok(done) => {
                let is_new = endpoint.operation == Operation::Pictures(OnPictures::Upload) && !done.saved.already;
                let status = if is_new { StatusCode::CREATED } else { StatusCode::OK };
                Ok(answer::respond(status, Some(&uploaded(&done))))
            }
            Err(wrong) => refused(endpoint, &wrong, &asker).await,
        };
    }
    let stream = EventStream::channel(async move |sender| {
        let steps = watch::Sender::new(Step::Received);
        let mut news = steps.subscribe();
        // Side by side, so that someone who reads slowly doesn't keep the others in line.
        let work = async move { received.finish(&steps).await };
        let tell = async {
            while news.changed().await.is_ok() {
                let step = *news.borrow_and_update();
                let event = match step {
                    Step::Received => continue,
                    Step::InLine(ahead) => Event::new("in_line", Json(json!({ "ahead": ahead }))),
                    Step::Making => Event::new("making", Json(json!({}))),
                };
                sender.send(event).await?;
            }
            Ok::<_, laravel::Error>(())
        };
        let (done, told) = tokio::join!(work, tell);
        told?;
        let last = match done {
            Ok(done) => Event::new("done", Json(uploaded(&done))),
            Err(wrong) => {
                let (_, error) = explain(endpoint, &wrong, &asker).await?;
                Event::new("failed", Json(json!({ "error": error })))
            }
        };
        sender.send(last).await
    });
    Ok(stream.without_end_event().into_response())
}

/// Who uploads, and in which language they read what is wrong with the file.
pub(super) struct Asker {
    pub(super) caller: Caller,
    language: Language,
}

impl Asker {
    pub(super) async fn of(caller: Caller, request: &Request) -> laravel::Result<Self> {
        let person = people::find(uuid(caller.user)).await?;
        let language = Language::of(
            person.and_then(|person| person.language).as_deref(),
            request.header("accept-language"),
        );
        Ok(Self { caller, language })
    }
}

/// Everything before the first byte of the file. It also finds out in which language to say what is wrong with it.
async fn begin(
    endpoint: &Endpoint,
    caller: Caller,
    host: Arc<ServerHost>,
    uploads: &Arc<Uploads>,
    request: &Request,
) -> laravel::Result<std::result::Result<(Upload, Asker), Response>> {
    let kind = match endpoint.operation {
        Operation::Pictures(OnPictures::GiveFilm) => "video/mp4",
        _ => "image/",
    };
    if !is_file(request, kind) {
        return Ok(Err(not_a_file()));
    }
    let asker = Asker::of(caller.clone(), request).await?;
    // It counts as a call, but doesn't take a turn from the calls of the editor while it arrives.
    let begun = match limits::enter(&caller).await? {
        Ok(_) => match incoming(endpoint, request) {
            Ok(incoming) => Upload::begin(uploads, host, caller, incoming, length_of(request)).await,
            Err(error) => Err(error.into()),
        },
        Err(too_many) => {
            let wait = too_many.wait.as_secs();
            Err(Error::TooMuch { wait }.into())
        }
    };
    Ok(match begun {
        Ok(upload) => Ok((upload, asker)),
        Err(wrong) => Err(refused(endpoint, &wrong, &asker).await?),
    })
}

fn incoming(endpoint: &Endpoint, request: &Request) -> Result<Incoming> {
    let asked = Asked::read(endpoint, request)?;
    Ok(match endpoint.operation {
        Operation::Pictures(OnPictures::Replace) => Incoming::For(asked.id()?),
        Operation::Pictures(OnPictures::GiveFilm) => Incoming::Film(asked.id()?),
        _ => Incoming::New(asked.query.get("name").cloned().unwrap_or_default()),
    })
}

/// As with JSON: a page of another site can't send these types without asking the browser first.
pub(super) fn is_file(request: &Request, kind: &str) -> bool {
    let ty = request.header("content-type").unwrap_or_default();
    let ty = ty.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    ty == "application/octet-stream" || ty.starts_with(kind)
}

pub(super) fn not_a_file() -> Response {
    let message = "send the file as it is, with `content-type: application/octet-stream` or its own type";
    let error = json!({ "code": "not_a_file", "message": message });
    answer::wrong(StatusCode::UNSUPPORTED_MEDIA_TYPE, &error, None)
}

/// How long a file will be, if whoever sends it says so.
pub(crate) fn length_of(request: &Request) -> Option<u64> {
    request.header("content-length")?.parse().ok()
}

pub(crate) fn uploaded(done: &Done) -> Json {
    json!({
        "picture": media::picture(&done.saved.view),
        "already": done.saved.already,
        "left_out": done.left_out.iter().copied().map(media::left_out).collect::<Vec<_>>(),
    })
}

async fn explain(endpoint: &Endpoint, wrong: &Wrong, asker: &Asker) -> laravel::Result<(StatusCode, Json)> {
    if let Wrong::Core(error) = wrong {
        answer::log(endpoint.name, error).await;
    }
    wrong.describe_to(&asker.caller, asker.language)
}

pub(super) async fn refused(endpoint: &Endpoint, wrong: &Wrong, asker: &Asker) -> laravel::Result<Response> {
    let (status, error) = explain(endpoint, wrong, asker).await?;
    Ok(answer::wrong(status, &error, wrong.wait()))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use futures_util::stream;
    use laravel::axum::body::{Body, Bytes};
    use laravel::prelude::*;

    use super::{Callers, OnPictures, Operation, RawRequest, Uploads, receive};
    use crate::api::ServerHost;
    use crate::api::endpoints::ENDPOINTS;

    struct Nobody;

    #[async_trait::async_trait]
    impl Callers for Nobody {
        async fn caller(&self, _: &Request) -> laravel::Result<Option<super::Caller>> {
            Ok(None)
        }
    }

    /// Anybody can ask, so nothing may be done for it.
    #[tokio::test]
    async fn nothing_is_read_of_a_file_from_somebody_who_is_not_signed_in() {
        let read = Arc::new(AtomicUsize::new(0));
        let pieces = stream::repeat_with({
            let read = Arc::clone(&read);
            move || {
                read.fetch_add(1, Ordering::Relaxed);
                Ok::<_, laravel::Error>(Bytes::from_static(&[0; 1_000]))
            }
        });
        let mut request = RawRequest::new(Body::from_stream(pieces));
        let headers = request.headers_mut();
        headers.insert("content-type", "application/octet-stream".parse().unwrap());
        let upload = Operation::Pictures(OnPictures::Upload);
        let endpoint = ENDPOINTS.iter().find(|endpoint| endpoint.operation == upload).unwrap();
        let host = Arc::new(ServerHost::start().unwrap());
        let answer = receive(endpoint, &Nobody, host, &Arc::new(Uploads::default()), request).await;
        assert_eq!(answer.unwrap().status(), 401);
        assert_eq!(read.load(Ordering::Relaxed), 0);
    }
}
