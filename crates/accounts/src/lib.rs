//! How people get in to a Componentor app, and stay in (record 0003; record 0006, Decision 23): passkeys,
//! an authenticator app, recovery codes, sessions, limits on tries, and the log of it all. The control
//! plane and every site use this same code.
//!
//! An app adds the provider [`Accounts`], and these tables in its own migrations: `people`, `sessions`,
//! `passkeys`, `second_steps`, `recovery_codes`, `rate_limits` and `audit_log`. Here a person is only a row in
//! `people`, with an ID, a round of sessions and the start of their protection. Their name, their other ways
//! in and what they may do are up to the app.

pub mod audit;
pub mod http;
mod kept;
pub mod keyed;
pub mod notes;
pub mod passkeys;
pub mod people;
mod provider;
pub mod proxies;
pub mod rate_limits;
pub mod second_step;
pub mod session;
pub mod testing;

pub use kept::{IN_TIME, NewApp, NewCodes, in_time};
pub use keyed::{hash as keyed_hash, hashes as keyed_hashes};
pub use provider::Accounts;
pub use proxies::Proxies;
