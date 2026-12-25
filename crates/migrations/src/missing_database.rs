//! Creates the database on a new machine, as Laravel's own `migrate` does.

use laravel::config::database::{ConnectionConfig, Source};
use laravel::db::{AssertSqlSafe, Connection, DatabaseError, DatabaseManager, Driver};

use crate::lock;

/// A database that the settings name and the server doesn't have.
#[derive(Debug)]
pub(crate) struct MissingDatabase {
    pub name: String,
    /// The same server, connecting to a database that always exists.
    server: ConnectionConfig,
}

impl MissingDatabase {
    /// `None` when the database exists. Any other problem is an error.
    pub async fn find(db: &Connection) -> laravel::Result<Option<Self>> {
        let Err(error) = lock::open(db).await else {
            return Ok(None);
        };
        let is_missing = error
            .downcast_ref::<DatabaseError>()
            .and_then(DatabaseError::as_server_error)
            .is_some_and(|server| server.code.as_deref() == Some("3D000") || server.mysql_errno == Some(1049));
        let config = db.configuration();
        match &config.source {
            Source::Url(url) if is_missing && config.write.is_none() => {
                let always_there = match db.driver() {
                    Driver::Postgres => "postgres",
                    _ => "information_schema",
                };
                let Some((name, url)) = replace_database(url, always_there) else {
                    return Err(error);
                };
                let mut server = config.clone();
                server.source = Source::Url(url);
                server.read = None;
                server.init_sql.clear();
                server.max_connections = 1;
                Ok(Some(Self { name, server }))
            }
            _ => Err(error),
        }
    }

    pub async fn create(self, db: &Connection, manager: &DatabaseManager) -> laravel::Result<()> {
        let sql = match db.driver() {
            Driver::Postgres => format!("CREATE DATABASE \"{}\"", self.name),
            _ => format!("CREATE DATABASE IF NOT EXISTS `{}`", self.name),
        };
        let server = manager.connect(self.server)?;
        let created = server.query(AssertSqlSafe(sql)).statement().await;
        server.close().await;
        match created {
            // Another copy that started at the same time was first.
            Err(_) if Self::find(db).await?.is_none() => Ok(()),
            created => created.map(drop),
        }
    }
}

/// The database that a URL names, and the URL with another one. `None` for a name that would need
/// quoting.
fn replace_database(url: &str, other: &str) -> Option<(String, String)> {
    let (scheme, rest) = url.split_once("://")?;
    let (address, options) = match rest.split_once('?') {
        Some((address, options)) => (address, format!("?{options}")),
        None => (rest, String::new()),
    };
    let (server, name) = address.rsplit_once('/')?;
    let is_plain = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-';
    if name.is_empty() || !name.bytes().all(is_plain) {
        return None;
    }
    Some((name.to_owned(), format!("{scheme}://{server}/{other}{options}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_database_changes_in_the_url() {
        for (url, name, server) in [
            (
                "postgres://a:b@host:5432/site",
                "site",
                "postgres://a:b@host:5432/other",
            ),
            (
                "mysql://a@host/my-site?ssl-mode=required",
                "my-site",
                "mysql://a@host/other?ssl-mode=required",
            ),
        ] {
            assert_eq!(
                replace_database(url, "other"),
                Some((name.to_owned(), server.to_owned()))
            );
        }
        for url in [
            "postgres://host",
            "postgres://host/",
            "postgres://host/a%22b",
            "sqlite::memory:",
        ] {
            assert_eq!(replace_database(url, "other"), None, "{url}");
        }
    }
}
