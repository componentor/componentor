use laravel::config;
use laravel::config::cors::{Allowed, Cors};

/// No other site's scripts may call this one. The framework lets any site call `api/*`, although without cookies.
/// Programs aren't browsers, and need no permission here.
#[config::section]
fn cors() -> Cors {
    Cors {
        paths: Vec::new(),
        origins: Allowed::Only(Vec::new()),
        ..Cors::default()
    }
}
