//! What someone who is blocked can still do (record 0003, Decision 52).

use laravel::http::{Next, Request, Response, middleware};
use laravel::session::Session;

use crate::bans;
use crate::http::handlers::blocked::PAGE;
use crate::http::handlers::visitor::go;
use crate::session;

/// Read about the block, appeal, download the data and delete the account. And answer a warning about site names, or
/// appeal what was decided about them, because that goes on during a block. And read and close our notices: new terms
/// apply to them too. The rest here is what those need:
/// a fresh check, undoing what a thief set up, and signing out.
///
/// Every route that isn't here is refused, so nobody has to think of this when they add one. Going to a provider
/// and asking for a passkey have other uses too, and their handlers let a blocked person have only a fresh check
/// and undoing.
fn may(method: &str, path: &str) -> bool {
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    match method {
        "GET" | "HEAD" => matches!(
            parts[..],
            ["account", "blocked" | "data" | "delete" | "confirm" | "notices"]
                | ["account", "cases", _]
                | ["sign-in", "undo"]
                | ["auth", _, "callback" | "return"]
        ),
        "POST" => matches!(
            parts[..],
            ["account", "blocked", "appeal"]
                | ["account", "cases", _, "answer" | "appeal"]
                | ["account", "notices", _, "close"]
                | ["account", "data" | "delete" | "keep" | "confirm"]
                | ["sign-in", "undo" | "passkey"]
                | ["sign-in", "passkey", "answer"]
                | ["auth", _]
                | ["sign-out" | "sign-out-everywhere"]
        ),
        _ => false,
    }
}

#[middleware]
pub async fn only_what_a_blocked_person_may(
    session: Session,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    if let Some(person) = session::person(&session)
        && !may(request.method().as_str(), request.uri().path())
        && bans::is_blocked(person).await?
    {
        return go(PAGE);
    }
    Ok(next.run(request).await)
}
