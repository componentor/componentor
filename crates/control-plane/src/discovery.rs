//! Proof that Laravel finds what this library defines, although it isn't named `app`. Each probe
//! below exists only in tests and is registered nowhere by hand.

use std::sync::atomic::{AtomicUsize, Ordering};

use laravel::config::cors::Cors;
use laravel::config::{self, Env, Section};
use laravel::console::{Console, command};
use laravel::event::{self, Event, listener};
use laravel::testing::prelude::*;

#[derive(Section)]
struct Probe {
    #[env("CONTROL_PLANE_PROBE", default = "unset")]
    value: String,
}

/// The same kind of function as in `src/config/`, for a section this app doesn't otherwise set.
#[config::section]
fn cors(_env: &Env) -> Cors {
    Cors {
        paths: vec!["probe/*".to_owned()],
        ..Cors::default()
    }
}

/// Answers with a fixed text.
#[command("probe:answer")]
async fn answer(console: &mut Console) -> laravel::Result<()> {
    console.info("the probe answered");
    Ok(())
}

struct Probed;

static HEARD: AtomicUsize = AtomicUsize::new(0);

#[listener]
async fn hear(_event: Event<Probed>) {
    HEARD.fetch_add(1, Ordering::SeqCst);
}

fn with_probe_setting() -> Application {
    crate::testing::configure()
        .with_env("CONTROL_PLANE_PROBE", "found")
        .create()
}

#[laravel::test(app = with_probe_setting)]
async fn settings_are_found(app: Application) {
    assert_eq!(app.config().section::<Probe>().value, "found");
    assert_eq!(app.config().cors.paths, ["probe/*"]);
}

#[laravel::test(app = crate::testing::create)]
async fn commands_are_found(app: Application) {
    app.command("probe:answer")
        .await
        .assert_successful()
        .assert_error_output_contains("the probe answered");
}

#[laravel::test(app = crate::testing::create)]
async fn listeners_are_found(_app: Application) -> laravel::Result<()> {
    event::dispatch(Probed).await?;
    assert_eq!(HEARD.load(Ordering::SeqCst), 1);
    Ok(())
}
