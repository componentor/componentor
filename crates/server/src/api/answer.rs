//! What a request is answered with, also when it goes wrong.

use componentor_accounts::rate_limits::{self, Who};
use componentor_core::Error;
use componentor_core::access::{Caller, Through};
use laravel::http::StatusCode;
use laravel::prelude::*;
use serde_json::{Value as Json, json};

use super::callers::Callers;
use super::endpoints::{Endpoint, Method, OnIcons, OnMenus, OnTypes, Operation};
use super::host::ServerHost;
use super::perform::{Asked, perform};
use super::pictures;
use crate::connections::addresses::{Door, Site};
use crate::connections::limits::CALL;
use crate::limits::{self, Counted, Turn};
use crate::refusals;

/// Somebody who may use the API now.
pub(super) struct Admitted {
    pub(super) caller: Caller,
    /// It counts until this is dropped.
    _turns: Vec<Turn>,
}

/// Who is calling, and whether they may do something now. Otherwise the answer that says why not.
pub(super) async fn admit(
    callers: &dyn Callers,
    request: &Request,
    only_reads: bool,
) -> laravel::Result<Result<Admitted, Response>> {
    let Some(caller) = callers.caller(request).await? else {
        let response = signed_out();
        let had_a_token = request.header("authorization").is_some();
        let challenge = Site::current().map(|site| site.challenge(Door::Api, had_a_token));
        return Ok(Err(match challenge {
            Some(challenge) => response.with_header("www-authenticate", challenge),
            None => response,
        }));
    };
    if let Through::Ai(connection) = &caller.through
        && let Ok(id) = connection.id.parse()
        && let Err(too_many) = rate_limits::attempt(CALL, Who::Person(id)).await?
    {
        let wait = too_many.wait.as_secs();
        return Ok(Err(refused(&Error::TooMuch { wait })));
    }
    // A window that stays open while somebody else signs in still has the words of the person before. Nothing that it
    // sends is done in another name.
    let is_for = request.header("x-person");
    if is_for.is_some_and(|person| person != caller.user.to_string()) {
        let error =
            json!({ "code": "other_person", "message": "somebody else is signed in now, and nothing was done" });
        return Ok(Err(respond(StatusCode::CONFLICT, Some(&json!({ "error": error })))));
    }
    if !only_reads && !is_json(request) {
        // A page of another site can't send this type without asking the browser first, so it can't make the
        // browser of someone who is signed in do something here.
        let message = "send `content-type: application/json` with everything that changes something";
        let error = json!({ "code": "not_json", "message": message });
        return Ok(Err(respond(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Some(&json!({ "error": error })),
        )));
    }
    let turns = if only_reads {
        limits::enter_to_read(&caller).await?
    } else {
        limits::enter(&caller).await?
    };
    Ok(match turns {
        Ok(turns) => Ok(Admitted { caller, _turns: turns }),
        Err(too_many) => {
            let wait = too_many.wait.as_secs();
            Err(refused(&Error::TooMuch { wait }))
        }
    })
}

/// Answer a request to `endpoint`. Who is calling comes first, before anything in the request is looked at.
pub(super) async fn to(
    endpoint: &Endpoint,
    callers: &dyn Callers,
    host: &ServerHost,
    request: Request,
) -> laravel::Result<Response> {
    let admitted = match admit(callers, &request, endpoint.method == Method::Get).await? {
        Ok(admitted) => admitted,
        Err(response) => return Ok(response),
    };
    let caller = &admitted.caller;
    let asked = Asked::read(endpoint, &request);
    if let Operation::Pictures(wanted) = endpoint.operation
        && endpoint.gives_file
    {
        let file = match asked {
            Ok(asked) => pictures::send(&Counted::new(), host, caller, wanted, &asked).await,
            Err(error) => Err(error),
        };
        return Ok(match file {
            Ok(file) => file,
            Err(error) => {
                log(endpoint.name, &error).await;
                refused(&error)
            }
        });
    }
    // What can't be read can be one.
    let is_save = matches!(endpoint.operation, Operation::Edit)
        && asked.as_ref().map_or(true, |asked| asked.body.get("save").is_some());
    let result = match asked {
        Ok(asked) => perform(&Counted::new(), host, caller, endpoint.operation, &asked).await,
        Err(error) => Err(error),
    };
    Ok(match result {
        Ok(Some(json))
            if matches!(
                endpoint.operation,
                Operation::Create
                    | Operation::Types(OnTypes::Create)
                    | Operation::Menus(OnMenus::Create)
                    | Operation::Icons(OnIcons::Add)
            ) =>
        {
            respond(StatusCode::CREATED, Some(&json))
        }
        Ok(Some(json)) => respond(StatusCode::OK, Some(&json)),
        Ok(None) => respond(StatusCode::NO_CONTENT, None),
        Err(error) => {
            log(endpoint.name, &error).await;
            refused_save(&error, is_save)
        }
    })
}

pub(super) fn signed_out() -> Response {
    let error = json!({ "code": "signed_out", "message": "sign in first" });
    respond(StatusCode::UNAUTHORIZED, Some(&json!({ "error": error })))
}

fn refused(error: &Error) -> Response {
    refused_save(error, false)
}

/// `is_save` is said in the answer. A window that saves can meet another version of this program while a site is updated, which
/// knows nothing of saves and refuses the request as it is. Only an answer that says this is about what somebody wrote.
fn refused_save(error: &Error, is_save: bool) -> Response {
    let (status, mut json) = describe(error);
    if is_save {
        json["is_save"] = true.into();
    }
    let wait = match error {
        Error::TooMuch { wait } => Some(*wait),
        _ => None,
    };
    wrong(status, &json, wait)
}

/// What is wrong, and after how many seconds it can be tried again.
pub(super) fn wrong(status: StatusCode, error: &Json, wait: Option<u64>) -> Response {
    let response = respond(status, Some(&json!({ "error": error })));
    match wait {
        Some(wait) => response.with_header("retry-after", wait.to_string()),
        None => response,
    }
}

pub(crate) fn is_json(request: &Request) -> bool {
    let ty = request.header("content-type").unwrap_or_default();
    let ty = ty.split(';').next().unwrap_or_default().trim();
    ty.eq_ignore_ascii_case("application/json")
}

/// What people may see depends on who they are, so no cache may keep an answer.
pub(super) fn respond(status: StatusCode, json: Option<&Json>) -> Response {
    let headers = [("cache-control", "no-store")];
    match json {
        Some(json) => (status, headers, Json(json.clone())).into_response(),
        None => (status, headers).into_response(),
    }
}

/// Refusals are written down, so that an owner can see what a tool tried (record 0006, decisions 16 and 19). What
/// fails on the server's side goes to its own log, because the answer doesn't tell.
pub async fn log(what: &str, error: &Error) {
    match error {
        Error::Refused(refusal) => refusals::note(refusal).await,
        Error::Port { .. } => tracing::error!(what, %error, "an operation failed"),
        _ => {}
    }
}

/// An error as an answer. `code` is for programs, `message` for people and AI tools.
pub fn describe(error: &Error) -> (StatusCode, Json) {
    let (status, code) = match error {
        Error::NotFound => (StatusCode::NOT_FOUND, "not_found"),
        Error::Refused(_) | Error::NotAllowed(_) => (StatusCode::FORBIDDEN, "refused"),
        Error::Overtaken(_) => (StatusCode::CONFLICT, "overtaken"),
        Error::ReadAgain(_) => (StatusCode::CONFLICT, "read_again"),
        Error::Conflict { .. } => (StatusCode::CONFLICT, "busy"),
        Error::Duplicate { .. } | Error::SlugTaken { .. } => (StatusCode::CONFLICT, "taken"),
        Error::Stopped(_) => (StatusCode::UNPROCESSABLE_ENTITY, "stopped"),
        Error::Fields(_) => (StatusCode::UNPROCESSABLE_ENTITY, "fields"),
        Error::Invalid(_) => (StatusCode::UNPROCESSABLE_ENTITY, "invalid"),
        Error::NeedsTitle => (StatusCode::UNPROCESSABLE_ENTITY, "needs_title"),
        Error::AboveUnpublished => (StatusCode::UNPROCESSABLE_ENTITY, "above_unpublished"),
        Error::InTrash => (StatusCode::UNPROCESSABLE_ENTITY, "in_trash"),
        Error::TooMuch { .. } => (StatusCode::TOO_MANY_REQUESTS, "too_much"),
        Error::NoRoom { .. } => (StatusCode::INSUFFICIENT_STORAGE, "no_room"),
        Error::DiskFull => (StatusCode::INSUFFICIENT_STORAGE, "disk_full"),
        _ => {
            let message = "something went wrong on the server. Nothing was changed";
            let error = json!({ "code": "failed", "message": message });
            return (StatusCode::INTERNAL_SERVER_ERROR, error);
        }
    };
    let mut json = match error {
        Error::Refused(refusal) => refusal.to_json(),
        Error::Overtaken(overtaken) => overtaken.to_json(),
        Error::SlugTaken { free, .. } => json!({ "free": free }),
        Error::TooMuch { wait } => json!({ "wait": wait }),
        Error::Stopped(objections) => json!({
            "plugins": objections
                .iter()
                .map(|objection| json!({ "name": objection.from, "why": objection.why, "about": objection.about }))
                .collect::<Json>(),
        }),
        Error::Fields(problems) => json!({
            "fields": problems
                .iter()
                .map(|problem| json!({ "field": problem.field, "label": problem.label, "message": problem.message }))
                .collect::<Json>(),
        }),
        _ => json!({}),
    };
    json["code"] = code.into();
    json["message"] = match error {
        Error::Conflict { .. } => "others are changing this right now, and nothing was done. Try again".into(),
        Error::Duplicate { .. } => "something else has this address or language already".into(),
        error => error.to_string().into(),
    };
    (status, json)
}

#[cfg(test)]
mod tests {
    use componentor_core::Error;

    use super::describe;

    /// What a database says about itself is for the log only.
    #[test]
    fn a_failure_tells_nothing_about_the_server() {
        let (status, json) = describe(&Error::Port {
            port: "storage",
            message: "password authentication failed".into(),
        });
        assert_eq!(status.as_u16(), 500);
        assert!(!json.to_string().contains("password"), "{json}");
    }
}
