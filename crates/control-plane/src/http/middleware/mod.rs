//! What stands in front of the pages.
//!
//! Every route with a session has a gate for people who are blocked ([`with_session`]), or for everyone but
//! staff ([`for_staff`]). The shared `with_session` of the accounts crate has neither, so it isn't given on
//! from here.

mod blocked;
mod staff;

pub use componentor_accounts::http::{account_page, promises_https, said, saying, strict_transport_security};
pub use staff::{for_staff, hide_staff_pages, is_staff};

use componentor_accounts::http::with_session_behind;
use laravel::http::MiddlewareGroup;

/// What a route needs that knows who is signed in. Someone who is blocked gets only the pages in `blocked.rs`.
#[must_use]
pub fn with_session() -> MiddlewareGroup {
    with_session_behind(blocked::only_what_a_blocked_person_may)
}
