use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::installations::Uncounted;
use crate::sign_in::{GitHubDriver, apple};

/// The name Laravel knows this library's settings, commands and listeners by.
pub const CRATE: &str = env!("CARGO_CRATE_NAME");

/// Laravel finds these by itself only in a library named `app`. Without this provider they would be
/// ignored silently. `src/discovery.rs` tests that they're found.
///
/// It also registers how GitHub is asked who someone is, and the website's views under
/// the `site::` namespace, built into the binary.
pub struct ControlPlane;

impl ServiceProvider for ControlPlane {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(CRATE, env);
    }

    fn register(&self, app: &mut Registrar) {
        app.discover(CRATE);
        app.instance(Uncounted::default());
        app.instance(apple::Addresses::default());
        app.instance(apple::Keys::default());
        app.social().extend("github", |_| GitHubDriver::default());
        app.views().namespace("site", laravel::embed!("resources/views"));
    }
}
