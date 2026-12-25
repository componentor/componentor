//! The control plane with stand-ins for Google and GitHub, for the browser tests and for trying the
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
extern crate componentor_control_plane as app;

#[path = "../tests/support/stand_in.rs"]
mod stand_in;

use std::process::ExitCode;

use stand_in::{SETTINGS, StandIn};

fn main() -> ExitCode {
    let port = std::env::var("STAND_IN_PORT").map_or(8002, |port| port.parse().expect("STAND_IN_PORT is a port"));
    let serving = std::env::args().nth(1).is_none_or(|command| command == "serve");
    let stand_in = if serving { StandIn::start(port) } else { StandIn::down() };

    app::configure()
        .with_envs(SETTINGS)
        .with_providers(move |providers| {
            providers.add(stand_in);
        })
        .run()
}
