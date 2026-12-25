//! The limits that only a site has, next to the shared ones.

use std::time::Duration;

use componentor_accounts::rate_limits::Limit;

/// Trying a wrong code for a setup, sign-in or invitation link, for each address (record 0003, Decision 31). A right one
/// always works.
pub const OPEN_LINK: Limit = Limit::new("open-link", 20, Duration::from_hours(1));

/// Inviting someone, for each person.
pub const INVITE: Limit = Limit::new("invite", 10, Duration::from_hours(24));
