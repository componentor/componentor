//! Who is calling.

use async_trait::async_trait;
use componentor_accounts::http::is_from_our_pages;
use componentor_core::access::{Caller, Through};
use laravel::prelude::*;

use crate::changes::id;
use crate::connections;
use crate::connections::addresses::{Door, Site};
use crate::people;

/// Finds out who a request is from. The API asks it first, and answers `401` when it doesn't know.
///
/// Whoever implements this vouches for the [`Caller`]: the core trusts it. So it must check a credential that
/// can't be made up, and take the connection's permissions from storage, never from the request.
#[async_trait]
pub trait Callers: Send + Sync {
    /// The caller, or `None` when the request doesn't prove who it's from.
    ///
    /// # Errors
    ///
    /// Returns an error when it can't be found out, such as when the database fails. Nobody gets in then.
    async fn caller(&self, request: &Request) -> laravel::Result<Option<Caller>>;
}

/// Whoever is signed in to the dashboard in this browser.
///
/// A browser sends its cookies also when another site makes it send something, so the session counts only for
/// what our own pages send. For everything else it's as if nobody had signed in. The person is read from the
/// database each time, so nobody gets in who signed out, was removed or isn't active any more a moment ago. What
/// they may do is up to the core, which reads their roles for every operation.
async fn signed_in(request: &Request) -> laravel::Result<Option<Caller>> {
    if !is_from_our_pages(request) {
        return Ok(None);
    }
    Ok(people::signed_in(request.session()?).await?.map(|person| Caller {
        user: id(person),
        through: Through::Dashboard,
    }))
}

/// A program that somebody has let use the API (record 0019, Decision 21), by the token that it sends. It can only do what that
/// person has switched on for it, as an AI tool can.
async fn connected(request: &Request) -> laravel::Result<Option<Caller>> {
    let Some(token) = request.bearer_token() else {
        return Ok(None);
    };
    if !Site::current().is_some_and(|site| site.is_asked_by(request)) {
        return Ok(None);
    }
    let connection = connections::with_token(token, Door::Api).await?;
    Ok(connection.map(|connection| {
        connections::note_use(&connection);
        connection.caller()
    }))
}

/// A connected program, or else whoever is signed in to the dashboard in this browser. Whoever sends a token is only who that
/// says, also when it's wrong.
#[derive(Debug, Clone, Copy)]
pub struct SignedInOrConnected;

#[async_trait]
impl Callers for SignedInOrConnected {
    async fn caller(&self, request: &Request) -> laravel::Result<Option<Caller>> {
        match request.header("authorization") {
            Some(_) => connected(request).await,
            None => signed_in(request).await,
        }
    }
}
