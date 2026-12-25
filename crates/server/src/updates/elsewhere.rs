//! Whether a program ended because of something outside it: its database can't be reached, its address can't be used, its
//! folder can't be written, or the disk is full (record 0012, Decision 24).
//!
//! That says nothing about the version, so it ends with [`NOT_ITS_FAULT`] and the starter finds out more. It's what this
//! version *believes*: one that can't reach the database any more because of a mistake of its own believes the same. So
//! the starter asks the version before it.

use std::error::Error as StdError;
use std::io::{self, ErrorKind};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};

use laravel::config::Config;
use laravel::db::DatabaseError;
use laravel::errors::Errors;

use super::link::{self, NOT_ITS_FAULT};
use super::programs::Programs;
use crate::start::folder::Called;

/// Whether the last error that was reported is one of those. A program that ends with an error reports that one last.
static LAST: AtomicBool = AtomicBool::new(false);

/// Look at each error of this program that is reported.
pub fn listen(errors: &mut Errors, _: &Config) {
    if link::has_starter() {
        errors.report_all(|error| LAST.store(error.chain().any(is_one), Ordering::Relaxed));
    }
}

/// How this program ends, so that its starter understands it.
pub fn say(called: &Called, ended: ExitCode) -> ExitCode {
    if !link::has_starter() || ended != ExitCode::FAILURE {
        return ended;
    }
    let cannot_write = || {
        let folder = called.place_for_programs();
        folder.is_some_and(|folder| Programs::of(&folder).try_to_write().is_err())
    };
    if LAST.load(Ordering::Relaxed) || cannot_write() {
        return ExitCode::from(NOT_ITS_FAULT);
    }
    ended
}

fn is_one(error: &(dyn StdError + 'static)) -> bool {
    if let Some(error) = error.downcast_ref::<DatabaseError>() {
        return match error {
            DatabaseError::Io(_) | DatabaseError::Tls(_) | DatabaseError::PoolTimedOut | DatabaseError::Password(_) => {
                true
            }
            DatabaseError::Database(error) => {
                error.is_lost_connection() || is_of_the_server(error.code.as_deref(), error.mysql_errno)
            }
            _ => false,
        };
    }
    error.downcast_ref::<io::Error>().is_some_and(|error| {
        matches!(
            error.kind(),
            ErrorKind::AddrInUse
                | ErrorKind::AddrNotAvailable
                | ErrorKind::PermissionDenied
                | ErrorKind::ReadOnlyFilesystem
                | ErrorKind::StorageFull
                | ErrorKind::QuotaExceeded
        )
    })
}

/// The database answers, and doesn't let anybody in, or has no room. By its code, and by its number with MySQL and
/// MariaDB.
fn is_of_the_server(code: Option<&str>, number: Option<u16>) -> bool {
    if let Some(number) = number {
        // Its disk is full, too many connections, not this user, a wrong password, no such database, a full table, not
        // from this computer, too many connections of this user, read-only, and no password.
        return matches!(
            number,
            1021 | 1040 | 1044 | 1045 | 1049 | 1114 | 1129 | 1130 | 1203 | 1226 | 1290 | 1698 | 1836
        );
    }
    let Some(code) = code else { return false };
    match code.parse::<u32>() {
        // SQLite: not permitted, read-only, the disk fails, it's full, and the file can't be opened. What is above these bits
        // says more. PostgreSQL's have five signs.
        Ok(number) if code.len() < 5 => matches!(number & 0xff, 3 | 8 | 10 | 13 | 14),
        // PostgreSQL: who may come in, no such database, no room, and its computer.
        _ => ["28", "3D", "53", "58"].iter().any(|class| code.starts_with(class)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_outside_the_program_is_told_from_what_is_its_own() {
        for kind in [
            ErrorKind::AddrNotAvailable,
            ErrorKind::StorageFull,
            ErrorKind::PermissionDenied,
        ] {
            let error = laravel::Error::from(io::Error::from(kind)).context("couldn't start");
            assert!(error.chain().any(is_one), "{kind:?}");
        }
        let refused = DatabaseError::from(io::Error::from(ErrorKind::ConnectionRefused));
        assert!(laravel::Error::from(refused).chain().any(is_one));
        for error in [
            laravel::Error::msg("a mistake"),
            laravel::Error::from(io::Error::from(ErrorKind::NotFound)),
            laravel::Error::from(DatabaseError::ColumnNotFound("title".into())),
        ] {
            assert!(!error.chain().any(is_one), "{error}");
        }
    }

    #[test]
    fn a_database_that_lets_nobody_in_is_told_from_a_wrong_question() {
        // Full, a file that can't be opened, a wrong password, no such database, and a full disk.
        for code in ["13", "1550", "28P01", "3D000", "53100"] {
            assert!(is_of_the_server(Some(code), None), "{code}");
        }
        // No such table, a value that must be the only one, and both of PostgreSQL.
        for code in ["1", "2067", "42P01", "23505"] {
            assert!(!is_of_the_server(Some(code), None), "{code}");
        }
        assert!(is_of_the_server(Some("28000"), Some(1045)));
        assert!(!is_of_the_server(Some("42S02"), Some(1146)));
        assert!(!is_of_the_server(None, None));
    }
}
