//! What the next page says to someone who has no session.
//!
//! A message usually waits in the session, under [`NOTICE`](crate::session::NOTICE). A visitor without one doesn't
//! get one for that, or strangers could make as many as they like. Then the address of the next page has the name of
//! the message instead. Anyone can write an address, so a page only says what is on its own list.

use laravel::http::Request;

const NAME: &str = "say";

/// The address of the page at `path` that says `message`.
#[must_use]
pub fn saying(path: &str, message: &str) -> String {
    format!("{path}?{NAME}={message}")
}

/// The message that the address of this page asks for, if it's one of `known`.
#[must_use]
pub fn said<'a>(request: &Request, known: &[&'a str]) -> Option<&'a str> {
    let mut asked = request
        .uri()
        .query()?
        .split('&')
        .filter_map(|part| part.split_once('='));
    let (_, message) = asked.find(|(name, _)| *name == NAME)?;
    known.iter().copied().find(|one| *one == message)
}
