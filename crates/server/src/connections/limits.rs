//! How often, how many and for how long. Strangers can call sign-in for tools, so nothing here grows without an
//! end.

use std::time::Duration;

use componentor_accounts::rate_limits::Limit;

const MINUTE: Duration = Duration::from_mins(1);
const DAY: Duration = Duration::from_hours(24);

/// How long a code works. A tool uses it at once.
pub const CODE_FOR: Duration = MINUTE.saturating_mul(5);
/// How long a tool can work before it gets a new token.
pub const ACCESS_FOR: Duration = MINUTE.saturating_mul(15);
/// When a person must have renewed a connection (record 0006, Decision 14).
pub const RENEW_WITHIN: Duration = DAY.saturating_mul(30);
/// When a connection that isn't used ends.
pub const UNUSED_FOR: Duration = DAY.saturating_mul(7);

/// How exactly a connection knows when it was last used. So a busy tool doesn't write at each call.
pub const NOTE_USE_EVERY: Duration = MINUTE;

/// A registration that nobody connected with.
pub const FORGET_UNUSED_CLIENT_AFTER: Duration = DAY;
/// A tool that no one has connected, since it was last used. Then it has to register again.
pub const FORGET_CLIENT_AFTER: Duration = DAY.saturating_mul(90);
/// How many registrations can wait for someone to connect with them.
pub const MOST_UNUSED_CLIENTS: u64 = 1_000;
/// How many connections one person can have.
pub const MOST_CONNECTIONS: u64 = 50;

/// Registering a tool, for each address.
pub const REGISTER: Limit = Limit::new("register-client", 10, Duration::from_hours(1));
/// Starting to connect a tool, for each address.
pub const AUTHORIZE: Limit = Limit::new("authorize-client", 60, Duration::from_mins(10));
/// Having a tool's own document fetched, for each person.
pub const FETCH_DOCUMENT: Limit = Limit::new("fetch-client", 20, Duration::from_hours(1));
/// Having a picture on the web fetched, for all the tools of one person (record 0009, Decision 22).
pub const FETCH_PICTURE: Limit = Limit::new("fetch-picture", 60, Duration::from_hours(1));
/// How many addresses for a picture a connection can have that it hasn't used.
pub const MOST_UPLOAD_ADDRESSES: u64 = 20;

/// Asking for tokens, for each address. One AI service may ask for many people from one address.
pub const TOKEN: Limit = Limit::new("client-token", 300, Duration::from_mins(10));
/// Calling a tool, for each connection.
pub const CALL: Limit = Limit::new("mcp-call", 300, Duration::from_mins(5));
