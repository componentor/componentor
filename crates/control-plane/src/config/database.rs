use laravel::config::database::Database;
use laravel::config::{self, Env};

/// The control plane's own database, never one that belongs to a site. `DATABASE_URL` selects the
/// driver by its scheme: `postgres://`, `mysql://` or `sqlite:`.
#[config::section]
fn database(env: &Env) -> Database {
    Database::from_env(env)
}
