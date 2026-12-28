//! The live connection of the dashboard: one long answer that says what changes, as server-sent events.
//!
//! | Event | When |
//! |---|---|
//! | `here` | everything until now is said |
//! | `news` | an entry changed. It says which, and not what is in it |
//! | `again` | too much happened to go through. The page reads what it shows again |
//! | `end` | the session has ended, or the person's rights changed |
//!
//! Each has its position in the change log as its id. A browser that has lost the connection sends the last one it
//! got, and goes on from there.

use componentor_accounts::http::is_from_our_pages;
use componentor_accounts::session;
use componentor_core::ports::Seq;
use laravel::http::sse::{Event, EventStream};
use laravel::prelude::*;
use serde_json::json;

use crate::api::ServerHost;
use crate::live::{Listener, Next, NotNow, Watch, Why};

#[derive(Debug)]
#[laravel::query]
struct Asked {
    /// Where the page was in the log when it was made.
    after: Option<i64>,
}

pub async fn stream(
    browser: Session,
    watch: Inject<Watch>,
    host: Inject<ServerHost>,
    request: Request,
) -> laravel::Result<Response> {
    // Another site can't read it, but it could make a browser open many.
    if !is_from_our_pages(&request) {
        return Ok(StatusCode::FORBIDDEN.into_response());
    }
    session::by_itself().await;
    let last = request.header("last-event-id").and_then(|id| id.parse().ok());
    let after = match last {
        Some(last) => Some(last),
        None => request.query::<Asked>().await?.after,
    };
    let mut listener = match Listener::open(watch.into(), host, &browser, after.map(Seq)).await? {
        Ok(listener) => listener,
        // As an event, because a script can't see the status of an answer.
        Err(NotNow::SignedOut) => {
            let stream = EventStream::channel(async |sender| sender.send(end(Why::SignedOut)).await);
            return Ok(stream.without_end_event().into_response());
        }
        Err(NotNow::TooMany) => return Ok(StatusCode::TOO_MANY_REQUESTS.into_response()),
    };
    let stream = EventStream::channel(async move |sender| {
        loop {
            #[cfg(unix)]
            let next = tokio::select! {
                next = listener.next() => next?,
                // Another version answers from now on. The browser comes back with the last id, so it misses nothing.
                () = crate::updates::link::leaving() => return Ok(()),
            };
            #[cfg(not(unix))]
            let next = listener.next().await?;
            let event = match next {
                Next::Here(at) => event("here", at, json!({})),
                Next::News(at, news) => event("news", at, news),
                Next::Again(at) => event("again", at, json!({})),
                Next::End(why) => return sender.send(end(why)).await,
            };
            sender.send(event).await?;
        }
    });
    Ok(stream.without_end_event().into_response())
}

fn end(why: Why) -> Event {
    let why = match why {
        Why::SignedOut => "signed_out",
        Why::Rights => "rights",
    };
    Event::new("end", Json(json!({ "why": why })))
}

fn event(name: &str, Seq(at): Seq, data: serde_json::Value) -> Event {
    Event::new(name, Json(data)).id(at.to_string())
}
