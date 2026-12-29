//! Files with icons. A set can come as one ZIP file, or as many files at once.
//!
//! The form of a page has the result at the top of the next page. A script asks for the same as JSON, to say it in the
//! window where an icon is chosen.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use componentor_core::operations::icons::{Added, IntoSet};
use componentor_core::{Error, Id};
use fluent_bundle::FluentArgs;
use laravel::axum::body::Body;
use laravel::axum::extract::Request as RawRequest;
use laravel::http::middleware::{LimitBody, LimitUploads};
use laravel::prelude::*;
use multer::Multipart;
use serde_json::json;

use super::super::content::{Desk, caller, no, say_no};
use super::super::media::up_to;
use super::super::visit::{Visit, go};
use super::{PAGE, mine, page_of};
use crate::api::ServerHost;
use crate::icons::{Brought, File, MOST_BYTES, MOST_FILES, Reason, bring_in_turn};
use crate::media;

/// What a form has besides its files, and around each of them.
const AROUND: u64 = 1024 * 1024;
/// How many files are named for each reason.
const NAMED: usize = 5;

pub fn routes(route: &mut Router) {
    // It counts for itself, as the library does, so that whoever sends too much is told so.
    route
        .post("/dashboard/icons/add", add)
        .middleware((LimitBody::none(), LimitUploads::none(), media::patience()));
}

/// What was in a form.
struct Form {
    set: String,
    files: Vec<File>,
}

/// Read a form. `None` when it had too much.
async fn read(visit: &Visit, sent: &media::Sent) -> laravel::Result<Option<Form>> {
    let mut form = Form {
        set: String::new(),
        files: Vec::new(),
    };
    let kind = visit.request.header("content-type").unwrap_or_default();
    // Any other form has no files.
    let Ok(boundary) = multer::parse_boundary(kind) else {
        return Ok(Some(form));
    };
    let is_over = Arc::new(AtomicBool::new(false));
    let pieces = up_to(sent, MOST_BYTES as u64 + AROUND, Arc::clone(&is_over));
    let mut parts = Multipart::new(pieces.into_data_stream(), boundary);
    let mut read = 0;
    // Half of a form is none: somebody would think that all of it came in.
    while let Some(part) = match parts.next_field().await {
        Ok(part) => part,
        Err(_) if is_over.load(Ordering::Relaxed) => return Ok(None),
        Err(_) => {
            return Ok(Some(Form {
                files: Vec::new(),
                ..form
            }));
        }
    } {
        let name = part
            .name()
            .and_then(|name| name.split('[').next())
            .unwrap_or_default()
            .to_owned();
        let file = part.file_name().map(str::to_owned);
        let bytes = match part.bytes().await {
            Ok(bytes) => bytes,
            Err(_) if is_over.load(Ordering::Relaxed) => return Ok(None),
            Err(_) => {
                return Ok(Some(Form {
                    files: Vec::new(),
                    ..form
                }));
            }
        };
        match (name.as_str(), file) {
            ("set", None) => form.set = String::from_utf8_lossy(&bytes).into_owned(),
            // Nothing was chosen.
            ("files", Some(name)) if name.is_empty() && bytes.is_empty() => {}
            ("files", Some(name)) => {
                read += bytes.len();
                if form.files.len() == MOST_FILES || read > MOST_BYTES {
                    return Ok(None);
                }
                form.files.push(File {
                    name,
                    bytes: bytes.into(),
                });
            }
            _ => {}
        }
    }
    Ok(Some(form))
}

async fn add(host: Inject<ServerHost>, session: Session, request: RawRequest) -> laravel::Result<Response> {
    let (parts, body) = request.into_parts();
    let request = Request::from_http(RawRequest::from_parts(parts, Body::empty()));
    let visit = Visit::begin(session, request).await?;
    let sent = media::Sent::new(body);
    // Nothing is read for somebody that we don't know.
    if visit.person.is_none() {
        return visit.sign_in_first();
    }
    let answer = save(&visit, host, &sent).await;
    // Before the answer, because browsers show one only when they have sent everything.
    sent.read_away(MOST_BYTES as u64 + AROUND).await;
    answer
}

/// What came of it, in words.
struct Said {
    text: String,
    /// What was left out of it, and why.
    left_out: Option<String>,
    /// Whether nothing came in at all.
    is_problem: bool,
    /// The set, when it's one.
    set: Option<Id>,
}

async fn save(visit: &Visit, host: Inject<ServerHost>, sent: &media::Sent) -> laravel::Result<Response> {
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let desk = match Desk::open(visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    if let Err(error) = desk.icons().may_add(&caller(person)).await {
        return no(visit, error, PAGE).await;
    }
    let is_script = visit.request.header("accept") == Some("application/json");
    let (said, back) = match read(visit, sent).await? {
        None => {
            let args = FluentArgs::from_iter([("files", MOST_FILES), ("most", MOST_BYTES >> 20)]);
            (problem(visit.text_with("icons-too-much", &args)?), PAGE.to_owned())
        }
        Some(form) => {
            let set = form.set.parse::<Id>().ok();
            let back = set.map_or_else(|| PAGE.to_owned(), page_of);
            if form.files.is_empty() {
                (problem(visit.text("choose-first")?), back)
            } else {
                match save_all(visit, &desk, set, form.files).await {
                    Ok(said) => (said, back),
                    Err(error) => match error.downcast_ref::<Error>() {
                        Some(core) if is_script => match say_no(visit, core).await? {
                            Some(text) => (problem(text), back),
                            None => return Err(error),
                        },
                        Some(core) => return no(visit, core.clone(), &back).await,
                        None => return Err(error),
                    },
                }
            }
        }
    };
    if is_script {
        let json = json!({
            "text": said.text, "left_out": said.left_out, "is_problem": said.is_problem,
            "set": said.set.map(|id| id.to_string()),
        });
        return Ok(Json(json).into_response());
    }
    if said.is_problem {
        visit.warn_with(said.text);
    } else {
        visit.say_but(said.text, said.left_out);
    }
    go(&said.set.map_or(back, page_of))
}

const fn problem(text: String) -> Said {
    Said {
        text,
        left_out: None,
        is_problem: true,
        set: None,
    }
}

/// Bring all of it, in `set`, or in a set of its own for each ZIP file and one for everything else.
async fn save_all(visit: &Visit, desk: &Desk, set: Option<Id>, files: Vec<File>) -> laravel::Result<Said> {
    let Some(person) = &visit.person else {
        return Err(Error::NotFound.into());
    };
    let (icons, me) = (desk.icons(), caller(person));
    let mut brought = bring_in_turn(files).await?;
    if set.is_some() {
        let all = brought.into_iter().fold(Brought::default(), |mut all, one| {
            all.icons.extend(one.icons);
            all.left_out.extend(one.left_out);
            all
        });
        brought = vec![all];
    }
    let mut left_out: Vec<(String, Reason)> = Vec::new();
    let mut lines = Vec::new();
    let mut sets = Vec::new();
    for one in brought {
        left_out.extend(one.left_out);
        if one.icons.is_empty() {
            continue;
        }
        let into = match set {
            Some(set) => IntoSet::Set(set),
            None => {
                let name = match one.zip {
                    Some(name) if !name.is_empty() => name,
                    _ => mine(visit)?,
                };
                // The same file once more is a newer version of the same set.
                let there = icons.list(&me).await?;
                let same = there
                    .iter()
                    .find(|view| view.set.name.to_lowercase() == name.to_lowercase());
                same.map_or(IntoSet::New(name), |view| IntoSet::Set(view.set.id))
            }
        };
        let added = icons.add(&me, &into, &one.icons).await?;
        lines.extend(line(visit, &added)?);
        // A new set in which nothing came isn't there.
        if !added.new.is_empty() || added.changed + added.same > 0 {
            sets.push(added.set.set.id);
        }
        left_out.extend(added.left_out.into_iter().map(|(name, why)| (name, why.into())));
    }
    let reasons = reasons(visit, left_out)?.join(" ");
    if lines.is_empty() {
        return Ok(problem(reasons));
    }
    Ok(Said {
        text: lines.join(" "),
        left_out: Some(reasons).filter(|reasons| !reasons.is_empty()),
        is_problem: false,
        set: match sets[..] {
            [one] => Some(one),
            _ => None,
        },
    })
}

/// What came of one set.
fn line(visit: &Visit, added: &Added) -> laravel::Result<Vec<String>> {
    let mut said = Vec::new();
    for (count, text) in [
        (added.new.len(), "icons-new"),
        (added.changed, "icons-changed"),
        (added.same, "icons-same"),
    ] {
        if count > 0 {
            let mut args = FluentArgs::from_iter([("count", count)]);
            args.set("set", added.set.set.name.as_str());
            said.push(visit.text_with(text, &args)?);
        }
    }
    Ok(said)
}

/// The files that were left out, together with why.
fn reasons(visit: &Visit, left_out: Vec<(String, Reason)>) -> laravel::Result<Vec<String>> {
    let mut by_reason: BTreeMap<Reason, Vec<String>> = BTreeMap::new();
    for (name, reason) in left_out {
        by_reason.entry(reason).or_default().push(name);
    }
    let said = by_reason.into_iter().map(|(reason, names)| {
        let more = names.len().saturating_sub(NAMED);
        let mut named = names[..names.len() - more].join(", ");
        if more > 0 {
            named += " ";
            named += &visit.text_with("icons-and-more", &FluentArgs::from_iter([("count", more)]))?;
        }
        let mut args = FluentArgs::from_iter([("names", named)]);
        args.set("count", names.len());
        visit.text_with(&text_of(reason), &args)
    });
    said.collect()
}

fn text_of(reason: Reason) -> String {
    format!("icons-out-{}", reason.as_str().replace('_', "-"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::languages::Language;

    #[test]
    fn every_reason_is_said_in_every_language() {
        for tag in ["en", "nb"] {
            let language = Language::from_tag(tag).unwrap();
            for reason in Reason::all() {
                let args = FluentArgs::from_iter([("names", "a.svg"), ("count", "1")]);
                let said = language.text(&text_of(reason), &args);
                assert!(said.is_ok_and(|said| said.contains("a.svg")), "{reason:?} in {tag}");
            }
        }
    }
}
