use std::path::PathBuf;

use laravel::Application;
use laravel::foundation::ApplicationBuilder;

/// A fresh application for tests, against the database in `DATABASE_URL`. CI runs every test on
/// PostgreSQL, MySQL, MariaDB and SQLite (Decision 19).
pub fn create() -> Application {
    configure().create()
}

pub fn configure() -> ApplicationBuilder {
    make_copies();
    componentor_accounts::testing::prepare(crate::configure(), env!("CARGO_MANIFEST_DIR"), "server")
}

/// Let the server's own program make the copies of pictures, as it does for the server. An application that isn't made by
/// [`configure`] needs this first.
pub fn make_copies() {
    crate::media::worker::use_program(server());
}

/// The server's own program, which makes the copies of a picture. Tests are other programs, somewhere below it.
fn server() -> PathBuf {
    let here = std::env::current_exe().unwrap_or_default();
    let name = format!("componentor-server{}", std::env::consts::EXE_SUFFIX);
    let built = here
        .ancestors()
        .map(|folder| folder.join(&name))
        .find(|program| program.is_file());
    built.expect("build the server first: cargo build -p componentor-server")
}
