//! The limits that only a site has, next to the shared ones.

use std::time::Duration;

use componentor_accounts::rate_limits::Limit;

/// Trying a wrong code for a setup, sign-in or invitation link, for each address (record 0003, Decision 31). A right one
/// always works.
pub const OPEN_LINK: Limit = Limit::new("open-link", 20, Duration::from_hours(1));

/// Inviting someone, for each person.
pub const INVITE: Limit = Limit::new("invite", 10, Duration::from_hours(24));

/// Using up a code that nobody here left for, for each address. Any page on the internet can make a browser ask for that, so
/// it never counts for signing in. After this many, a code runs out by itself, within a minute.
pub const USE_UP_CODE: Limit = Limit::new("use-up-code", 10, Duration::from_hours(1));

/// Coming back from componentor.com to sign in, for each address. One that worked doesn't count.
pub const SIGN_IN_FROM_THERE: Limit = Limit::new("sign-in-from-there", 60, Duration::from_hours(1));
