use std::time::Duration;

use laravel::config::database::{ConnectionConfig, Database, Endpoint, Source};
use laravel::config::{self, Env};

/// How long a change waits for another one. SQLite takes one at a time, and a new version may be changing the database while
/// people save (record 0012, Decision 30).
pub const CHANGES_WAIT: Duration = Duration::from_mins(2);

/// One connection, chosen by `DB_CONNECTION` and `DATABASE_URL`. The URL's scheme selects the
/// driver: `postgres://`, `mysql://` or `sqlite:`. All three are built in (Decision 18).
#[config::section]
fn database(env: &Env) -> Database {
    let mut database = Database::from_env(env);
    for connection in database.connections.values_mut() {
        let is_file = is_file(connection);
        if let Source::Url(url) = &mut connection.source
            && is_file
        {
            wait_for_others(url);
            // Those who save wait on connections of their own, so whoever reads always gets one.
            connection.read.get_or_insert_with(|| Endpoint::new(url.clone()));
            connection.acquire_timeout = CHANGES_WAIT.into();
        }
    }
    database
}

/// Whether the default connection is a SQLite file, where a change can wait for another one.
#[must_use]
pub fn changes_wait(database: &Database) -> bool {
    database.connections.get(&database.default).is_some_and(is_file)
}

fn is_file(connection: &ConnectionConfig) -> bool {
    matches!(&connection.source, Source::Url(url) if url.starts_with("sqlite:") && !url.contains(":memory:"))
}

fn wait_for_others(url: &mut String) {
    if !url.contains("busy_timeout=") {
        url.push(if url.contains('?') { '&' } else { '?' });
        url.push_str(&format!("busy_timeout={}", CHANGES_WAIT.as_millis()));
    }
}

#[cfg(test)]
mod tests {
    use super::wait_for_others;

    #[test]
    fn a_change_of_a_file_waits_for_the_one_before_unless_the_server_says_how_long() {
        for (url, with) in [
            (
                "sqlite:///a/b.sqlite?mode=rwc",
                "sqlite:///a/b.sqlite?mode=rwc&busy_timeout=120000",
            ),
            ("sqlite:b.sqlite", "sqlite:b.sqlite?busy_timeout=120000"),
            ("sqlite:b.sqlite?busy_timeout=9", "sqlite:b.sqlite?busy_timeout=9"),
        ] {
            let mut found = url.to_owned();
            wait_for_others(&mut found);
            assert_eq!(found, with);
        }
    }
}
