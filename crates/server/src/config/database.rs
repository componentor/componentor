use laravel::config::database::Database;
use laravel::config::{self, Env};

/// One connection, chosen by `DB_CONNECTION` and `DATABASE_URL`. The URL's scheme selects the
/// driver: `postgres://`, `mysql://` or `sqlite:`. All three are built in (Decision 18).
#[config::section]
fn database(env: &Env) -> Database {
    Database::from_env(env)
}
