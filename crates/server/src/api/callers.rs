//! Who is calling.

use async_trait::async_trait;
use componentor_accounts::http::is_from_our_pages;
use componentor_core::access::{Caller, Through};
use laravel::prelude::*;

use crate::changes::id;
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
#[derive(Debug, Clone, Copy)]
pub struct SignedIn;

#[async_trait]
impl Callers for SignedIn {
    async fn caller(&self, request: &Request) -> laravel::Result<Option<Caller>> {
        if !is_from_our_pages(request) {
            return Ok(None);
        }
        Ok(people::signed_in(request.session()?).await?.map(|person| Caller {
            user: id(person),
            through: Through::Dashboard,
        }))
    }
}
