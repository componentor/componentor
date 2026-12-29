//! Files from a form, for browsers without scripts. They come together in one request, and go the same way as those of
//! the API from there: the same limits, the same line and the same checks.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use componentor_core::operations::library::Incoming;
use componentor_core::{Error, Id};
use fluent_bundle::FluentArgs;
use futures_util::{StreamExt as _, stream};
use laravel::axum::body::Body;
use laravel::axum::extract::Request as RawRequest;
use laravel::config::config;
use laravel::http::middleware::{LimitBody, LimitUploads};
use laravel::prelude::*;
use multer::Multipart;
use tokio::sync::watch;

use super::super::content::{caller, say_no};
use super::super::visit::{Visit, go};
use super::{LIBRARY, page_of};
use crate::api::ServerHost;
use crate::config::pictures::Pictures;
use crate::limits;
use crate::media::{self, Done, Place, Received, TooSlow, Upload, Uploads, Whose, Wrong, fast_enough};
use crate::people::Person;

/// How many of the largest files fit in one form.
pub const TOGETHER: u32 = 4;
/// What a form has besides its files.
const AROUND: u64 = 64 * 1024;
/// However small they are.
const MOST_IN_A_FORM: usize = 20;

pub fn routes(route: &mut Router) {
    // They count for themselves, so that whoever sends too much is told so, on the page they came from.
    route.post("/dashboard/media/upload", several).middleware((
        LimitBody::none(),
        LimitUploads::none(),
        media::patience(),
    ));
    route.post("/dashboard/media/{id}/replace", replace).middleware((
        LimitBody::none(),
        LimitUploads::none(),
        media::patience(),
    ));
}

/// A form that is read once it's known who sends it. Each file goes straight to where it stays, so it's written once.
struct Form {
    visit: Visit,
    sent: media::Sent,
    /// The most bytes of all of it.
    most: u64,
    /// Whether it was larger than it may be.
    is_over: Arc<AtomicBool>,
}

/// A file with its name, or what is wrong with it.
type File = (String, Result<Received, Wrong>);

impl Form {
    /// `files` is how many of the largest ones it can have.
    async fn begin(session: Session, request: RawRequest, files: u32) -> laravel::Result<Self> {
        let most = largest().saturating_mul(files.into()).saturating_add(AROUND);
        let is_over = Arc::new(AtomicBool::new(false));
        let (parts, body) = request.into_parts();
        let request = Request::from_http(RawRequest::from_parts(parts, Body::empty()));
        Ok(Self {
            visit: Visit::begin(session, request).await?,
            sent: media::Sent::new(body),
            most,
            is_over,
        })
    }

    /// Before the answer, because browsers show one only when they have sent everything. Nothing is read for somebody that
    /// we don't know.
    async fn read_away(&self) {
        if self.visit.person.is_some() {
            self.sent.read_away(self.most).await;
        }
    }

    /// Receive the files that are in it under this name. `None` when there were too many.
    async fn read(
        &self,
        name: &str,
        place: &Place,
        host: &Arc<ServerHost>,
        person: &Person,
        incoming: impl Fn(&str) -> Incoming,
    ) -> laravel::Result<Option<Vec<File>>> {
        let kind = self.visit.request.header("content-type").unwrap_or_default();
        // Any other form has no files.
        let Ok(boundary) = multer::parse_boundary(kind) else {
            return Ok(Some(Vec::new()));
        };
        let pieces = up_to(&self.sent, self.most, Arc::clone(&self.is_over));
        let mut parts = Multipart::new(pieces.into_data_stream(), boundary);
        let mut files: Vec<File> = Vec::new();
        loop {
            let part = parts.next_field().await;
            if self.is_over.load(Ordering::Relaxed) {
                return Ok(None);
            }
            let mut part = match part {
                Ok(Some(part)) => part,
                Ok(None) => return Ok(Some(files)),
                // The rest never came. Those that are here are kept.
                Err(_) => {
                    if files.iter().all(|(_, file)| file.is_ok()) {
                        files.push((String::new(), Err(Wrong::Broken)));
                    }
                    return Ok(Some(files));
                }
            };
            let file = part.file_name().and_then(|name| name.rsplit(['/', '\\']).next());
            // `files[]` is a list of them, as frameworks write it.
            let is_ours = part.name().and_then(|name| name.split('[').next()) == Some(name);
            let Some(file) = file.filter(|_| is_ours).map(str::to_owned) else {
                continue;
            };
            let first = part.chunk().await.transpose();
            // Nothing was chosen.
            if first.is_none() && file.is_empty() {
                continue;
            }
            if files.len() == MOST_IN_A_FORM {
                return Ok(None);
            }
            // A form says how large all of it is, but not how large each file is.
            let upload = Upload::begin_in(place.clone(), Arc::clone(host), caller(person), incoming(&file), None);
            let received = match upload.await {
                Ok(upload) => {
                    let pieces = stream::iter(first).chain(part);
                    let pieces = pieces.map(|piece| piece.map_err(|error| laravel::Error::msg(error.to_string())));
                    upload.receive(pieces).await
                }
                Err(wrong) => Err(wrong),
            };
            files.push((file, received));
        }
    }
}

fn largest() -> u64 {
    config().section::<Pictures>().largest()
}

/// What is `sent` until it has more than `most` bytes, and then an error.
pub fn up_to(sent: &media::Sent, most: u64, is_over: Arc<AtomicBool>) -> Body {
    let body = Box::pin(fast_enough(sent.pieces()).map(|piece| match piece {
        Ok(piece) => piece.map_err(laravel::Error::from),
        Err(TooSlow) => Err(laravel::Error::msg("the files arrive too slowly")),
    }));
    let pieces = stream::try_unfold((body, 0), move |(mut body, read)| {
        let is_over = Arc::clone(&is_over);
        async move {
            let Some(piece) = body.next().await.transpose()? else {
                return Ok(None);
            };
            let read = read + piece.len() as u64;
            if read > most {
                is_over.store(true, Ordering::Relaxed);
                return Err(laravel::Error::msg("the files are too large"));
            }
            Ok(Some((piece, (body, read))))
        }
    });
    Body::from_stream(pieces)
}

async fn several(
    host: Inject<ServerHost>,
    uploads: Inject<Uploads>,
    session: Session,
    request: RawRequest,
) -> laravel::Result<Response> {
    let form = Form::begin(session, request, TOGETHER).await?;
    let answer = save_all(&form, host.into(), uploads.into()).await;
    form.read_away().await;
    answer
}

async fn save_all(form: &Form, host: Arc<ServerHost>, uploads: Arc<Uploads>) -> laravel::Result<Response> {
    let visit = &form.visit;
    let Some(person) = visit.person.clone() else {
        return visit.sign_in_first();
    };
    if let Err(too_many) = limits::enter(&caller(&person)).await? {
        return visit.slow_down(too_many).await;
    }
    if !person.access.has("upload_files") {
        return visit.refused().await;
    }
    // They are on the disk as soon as they arrive, so they have their places before that.
    let Some(place) = uploads.place(Whose::of(&caller(&person)), TOGETHER as usize) else {
        visit.warn_with(explain(visit, Wrong::NoPlace).await?);
        return go(LIBRARY);
    };
    let sent = form
        .read("files", &place, &host, &person, |name| Incoming::New(name.to_owned()))
        .await?;
    let Some(files) = sent else {
        let most = (largest() >> 20) * u64::from(TOGETHER);
        visit.warn_with(visit.text_with("upload-too-much", &FluentArgs::from_iter([("most", most)]))?);
        return go(LIBRARY);
    };
    if files.is_empty() {
        visit.warn("choose-first")?;
        return go(LIBRARY);
    }
    let (mut new, mut said, mut went_well) = (0, Vec::new(), true);
    for (name, file) in files {
        let about = |text: String| {
            if name.is_empty() {
                text
            } else {
                format!("{name}: {text}")
            }
        };
        match finish(file).await {
            Ok(Done { saved, .. }) if saved.already => {
                let args = FluentArgs::from_iter([("name", saved.view.picture.name)]);
                said.push(about(format!("{}.", visit.text_with("upload-same", &args)?)));
            }
            Ok(done) => {
                new += 1;
                if !done.left_out.is_empty() {
                    said.push(about(visit.text("upload-left-out")?));
                }
            }
            Err(wrong) => {
                went_well = false;
                said.push(about(explain(visit, wrong).await?));
            }
        }
    }
    if new > 0 {
        said.insert(
            0,
            visit.text_with("upload-done", &FluentArgs::from_iter([("count", new)]))?,
        );
    }
    let said = said.join(" ");
    if went_well {
        visit.say_text(said);
    } else {
        visit.warn_with(said);
    }
    go(LIBRARY)
}

async fn replace(
    Params(id): Params<String>,
    host: Inject<ServerHost>,
    uploads: Inject<Uploads>,
    session: Session,
    request: RawRequest,
) -> laravel::Result<Response> {
    let form = Form::begin(session, request, 1).await?;
    let answer = save_instead(&form, id, host.into(), uploads.into()).await;
    form.read_away().await;
    answer
}

async fn save_instead(
    form: &Form,
    id: String,
    host: Arc<ServerHost>,
    uploads: Arc<Uploads>,
) -> laravel::Result<Response> {
    let visit = &form.visit;
    let Some(person) = visit.person.clone() else {
        return visit.sign_in_first();
    };
    if let Err(too_many) = limits::enter(&caller(&person)).await? {
        return visit.slow_down(too_many).await;
    }
    let Ok(id) = id.parse::<Id>() else {
        return visit.missing().await;
    };
    if !person.access.has("upload_files") {
        return visit.refused().await;
    }
    let Some(place) = uploads.place(Whose::of(&caller(&person)), 1) else {
        visit.warn_with(explain(visit, Wrong::NoPlace).await?);
        return go(&page_of(id));
    };
    let sent = form.read("file", &place, &host, &person, |_| Incoming::For(id)).await?;
    let Some(files) = sent else {
        let most = largest() >> 20;
        visit.warn_with(visit.text_with("picture-too-large", &FluentArgs::from_iter([("most", most)]))?);
        return go(&page_of(id));
    };
    let Some((_, file)) = files.into_iter().next() else {
        visit.warn("choose-first")?;
        return go(&page_of(id));
    };
    match finish(file).await {
        Ok(_) => visit.say("replaced-text")?,
        Err(Wrong::Core(error)) => return super::super::content::no(visit, error, &page_of(id)).await,
        Err(wrong) => visit.warn_with(explain(visit, wrong).await?),
    }
    go(&page_of(id))
}

/// Make a file that is here a picture in the library.
async fn finish(file: Result<Received, Wrong>) -> Result<Done, Wrong> {
    file?.finish(&watch::Sender::default()).await
}

/// What is wrong with a file, and what to do about it.
async fn explain(visit: &Visit, wrong: Wrong) -> laravel::Result<String> {
    if let Some(said) = wrong.say(visit.language).map_err(laravel::Error::msg)? {
        // The texts about pictures that say what to do in two sentences leave out the period of the first.
        return Ok(match said.advice {
            Some(advice) => format!("{}. {advice}", said.message),
            None => said.message,
        });
    }
    let error = match wrong {
        Wrong::Core(error) => error,
        _ => Error::NotFound,
    };
    match say_no(visit, &error).await? {
        Some(text) => Ok(text),
        None if error == Error::NotFound => visit.text("missing-text"),
        None => Err(error.into()),
    }
}
