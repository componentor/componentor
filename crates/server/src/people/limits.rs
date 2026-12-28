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

/// Trying a wrong password, for each address (record 0001, Decision 66). A right one doesn't count.
pub const PASSWORD: Limit = Limit::new("password", 20, Duration::from_mins(10));

/// Trying a wrong password for one email address, from anywhere, whether or not anyone here has it. Whoever uses it up keeps
/// the password from working for a while, but not a passkey, a recovery code or a link from the server.
pub const PASSWORD_FOR_ONE: Limit = Limit::new("password-for-one", 50, Duration::from_hours(1));

/// Trying a wrong password while signed in, for each person. It's counted apart, so that a stranger who guesses can't keep
/// them from it.
pub const PASSWORD_TO_CONFIRM: Limit = Limit::new("password-to-confirm", 10, Duration::from_mins(10));

/// Failures that nobody needs to read about, such as for an address that nobody here has. It never refuses anything.
pub const NOT_WRITTEN_DOWN: Limit = Limit::new("not-written-down", u64::MAX, Duration::from_mins(1));
