//! What plugins have in the API, under `/plugins/<plugin>/` (record 0019, Decision 29). Who is calling, the limits and the right
//! that a resource needs are the site's to check. The plugin never sees how somebody signed in.

use std::time::Duration;

use componentor_accounts::rate_limits::{self, Limit};
use componentor_core::access::{Caller, Through};
use componentor_plugin_host::Failed;
use componentor_plugin_host::limits::Purpose;
use componentor_plugin_package::Permission;
use componentor_plugin_sdk::api::{Answer, Asked};
use laravel::http::middleware::LimitBody;
use laravel::prelude::*;
use serde_json::{Value as Json, json};

use super::LARGEST_BODY;
use super::answer::{Admitted, admit, respond, wrong};
use super::callers::Callers;
use crate::changes::uuid;
use crate::languages::Language;
use crate::plugins::remembered::{HEADER, Known};
use crate::plugins::set::{How, Ready};
use crate::{people, plugins};

/// What is open to everybody is for visitors, each of whom does little.
const OPEN: Limit = Limit::new("plugin-api", 600, Duration::from_mins(10));
/// So many parts can stand after the name of a resource.
const DEEPEST: usize = 4;

pub(super) fn routes(route: &mut Router) {
    let mut path = "/v1/plugins/{plugin}/{resource}".to_owned();
    for depth in 0..=DEEPEST {
        if depth > 0 {
            path.push_str(&format!("/{{part{depth}}}"));
        }
        let limit = || LimitBody::bytes(LARGEST_BODY);
        route.get(&path, answer).middleware(limit());
        route.post(&path, answer).middleware(limit());
        route.put(&path, answer).middleware(limit());
        route.patch(&path, answer).middleware(limit());
        route.delete(&path, answer).middleware(limit());
    }
}

/// Whoever is calling.
enum Who {
    Caller(Caller),
    /// Anybody. The plugin knows them again when it may, and gets nothing else about them.
    Visitor(Option<Known>),
}

impl Who {
    fn anybody(plugin: Option<&std::sync::Arc<Ready>>, request: &Request) -> laravel::Result<Self> {
        let may = plugin.filter(|plugin| plugin.may(&Permission::RememberVisitors));
        let known =
            may.map(|plugin| Known::of_program(plugin, request.headers()).map_or_else(|| Known::new(plugin), Ok));
        Ok(Self::Visitor(known.transpose()?))
    }
}

fn no(status: StatusCode, code: &str, message: &str) -> Response {
    wrong(status, &json!({ "code": code, "message": message }), None)
}

async fn answer(callers: Inject<dyn Callers>, request: Request) -> laravel::Result<Response> {
    let reads = request.method() == laravel::http::Method::GET;
    let nothing = || no(StatusCode::NOT_FOUND, "not_found", "there is no such address");
    let (slug, name) = (
        request.route("plugin").unwrap_or_default(),
        request.route("resource").unwrap_or_default(),
    );
    let set = plugins::of(&request);
    let plugin = set.plugin(slug);
    let found = plugin.and_then(|plugin| Some((plugin, plugin.manifest()?.api.get(name)?)));
    let is_open = found.is_some_and(|(_, resource)| resource.needs.is_none());
    // What is there is only for those who are let in, so they're asked first.
    let who = if is_open {
        if let Err(too_many) = rate_limits::attempt(OPEN, request.ip()).await? {
            let slow = no(
                StatusCode::TOO_MANY_REQUESTS,
                "too_much",
                "that was too often. Wait a little",
            );
            return Ok(slow.with_header("retry-after", too_many.wait.as_secs().to_string()));
        }
        Who::anybody(plugin, &request)?
    } else {
        match admit(&*callers, &request, reads).await? {
            Ok(Admitted { caller, .. }) => Who::Caller(caller),
            Err(response) => return Ok(response),
        }
    };
    let Some((plugin, resource)) = found else {
        return Ok(nothing());
    };
    if let Who::Caller(caller) = &who
        && let Through::Ai(given) = &caller.through
    {
        // The core asks about everything else.
        let may = given.may.plugins
            && if reads {
                given.may.read
            } else {
                given.may.read && given.may.write
            };
        if !may {
            let message = "this program wasn't given permission to use what plugins have here, or to change it. The person who \
                           connected it can change that";
            return Ok(no(StatusCode::FORBIDDEN, "refused", message));
        }
    }
    let person = match (&who, &resource.needs) {
        (Who::Caller(caller), Some(needs)) => {
            let person = people::find(uuid(caller.user)).await?;
            let Some(person) = person.filter(|person| person.access.has(needs)) else {
                return Ok(no(StatusCode::FORBIDDEN, "refused", "you may not do this"));
            };
            Some(person)
        }
        _ => None,
    };
    let function = if reads { &resource.reads } else { &resource.changes };
    let Some(function) = function else {
        return Ok(no(
            StatusCode::METHOD_NOT_ALLOWED,
            "not_here",
            "this can't be done here",
        ));
    };
    let sent = request.content().map(|body| &body[..]).unwrap_or_default();
    let body = if sent.iter().all(u8::is_ascii_whitespace) {
        Json::Null
    } else {
        match serde_json::from_slice(sent) {
            Ok(body) => body,
            Err(error) => {
                let message = format!("this isn't JSON: {error}");
                return Ok(no(StatusCode::UNPROCESSABLE_ENTITY, "invalid", &message));
            }
        }
    };
    let query = form_urlencoded::parse(request.uri().query().unwrap_or_default().as_bytes());
    let parts = (1..=DEEPEST).map_while(|depth| request.route(&format!("part{depth}")));
    let asked = Asked {
        method: request.method().to_string(),
        resource: name.to_owned(),
        path: parts.map(str::to_owned).collect(),
        query: query.into_owned().collect(),
        body,
        is_program: match &who {
            Who::Caller(caller) => matches!(caller.through, Through::Ai(_)),
            Who::Visitor(_) => true,
        },
        key: match &who {
            Who::Visitor(known) => known.as_ref().map(Known::key),
            Who::Caller(_) => None,
        },
        language: match &person {
            Some(person) => Language::of(person.language.as_deref(), None),
            None => Language::preferred(request.header("accept-language").unwrap_or_default()),
        }
        .tag()
        .to_owned(),
    };
    let how = How {
        person: person.map(|person| person.id),
        caller: match &who {
            Who::Caller(caller) => Some(caller.clone()),
            Who::Visitor(_) => None,
        },
        only_reads: reads,
        is_strangers: is_open,
        ..How::new(Purpose::Saving)
    };
    let read = |answer: Json| {
        let answer: Answer = serde_json::from_value(answer).map_err(|error| error.to_string())?;
        if answer.remember && !matches!(who, Who::Visitor(Some(_))) {
            return Err("only a resource that is `open` remembers visitors, with the permission for it".to_owned());
        }
        match answer.status {
            200..300 | 400..500 => Ok(answer),
            status => Err(format!("it can't answer with the status {status}")),
        }
    };
    let input = serde_json::to_value(&asked)?;
    Ok(match plugin.ask(how, function, &input, read, |_| {}).await {
        Ok(answer) => {
            let status = StatusCode::from_u16(answer.status).unwrap_or(StatusCode::OK);
            let body = (!answer.body.is_null()).then_some(&answer.body);
            let response = respond(status, body);
            let response = match answer.total {
                Some((all, pages)) => response
                    .with_header("x-total", all.to_string())
                    .with_header("x-total-pages", pages.to_string()),
                None => response,
            };
            match &who {
                Who::Visitor(Some(known)) if answer.remember => response.with_header(HEADER, known.token().to_owned()),
                _ => response,
            }
        }
        // What it says is a sentence for whoever asked.
        Err(Failed::Said(why)) => {
            let why: String = why.chars().take(500).collect();
            no(StatusCode::UNPROCESSABLE_ENTITY, "invalid", &why)
        }
        Err(why) => {
            tracing::warn!(plugin = slug, resource = name, %why, "a plugin gave the API no answer");
            no(
                StatusCode::SERVICE_UNAVAILABLE,
                "plugin_failed",
                "the plugin gave no answer",
            )
        }
    })
}
