//! The control plane with stand-ins for Google, GitHub and Apple, for the browser tests and for trying the
//! sign-in pages without real apps at the providers:
//!
//! ```text
//! cd crates/control-plane
//! cargo run --example stand_in -- migrate
//! cargo run --example stand_in
//! ```
//!
//! It takes the same settings and commands as the real program. The stand-ins listen on
//! `STAND_IN_PORT`, or 8002. An example is never part of a release build.
//!
//! What Apple tells us by itself can be tried too:
//!
//! ```text
//! curl -s 'http://127.0.0.1:8002/apple/notice?type=consent-revoked&email=ann@example.com' |
//!     curl -s -i http://localhost:8001/auth/apple/notices -H 'Content-Type: application/json' --data-binary @-
//! ```
extern crate componentor_control_plane as app;

#[path = "../tests/support/stand_in.rs"]
mod stand_in;

use std::process::ExitCode;

use stand_in::{SETTINGS, StandIn, apple_keys};

fn main() -> ExitCode {
    let port = std::env::var("STAND_IN_PORT").map_or(8002, |port| port.parse().expect("STAND_IN_PORT is a port"));
    let serving = std::env::args().nth(1).is_none_or(|command| command == "serve");
    let stand_in = if serving { StandIn::start(port) } else { StandIn::down() };

    // The days of the terms can be set to something else, also to nothing.
    let days = apple_keys::DAYS
        .into_iter()
        .filter(|(name, _)| std::env::var_os(name).is_none());
    app::configure()
        .with_envs(SETTINGS)
        .with_envs(days)
        .with_envs(apple_keys::keys_only())
        .with_providers(move |providers| {
            providers.add(stand_in);
        })
        .run()
}
