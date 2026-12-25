//! One lock per database, so that only one program at a time migrates it.
//!
//! The lock belongs to a connection to the database, or to an open file for SQLite. When the process
//! ends, however it ends, the lock is gone.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::PathBuf;

use std::time::Duration;

use laravel::ErrorContext as _;
use laravel::db::{Connection, DatabaseError, Driver, Transaction};

/// Any number, as long as it never changes: "migrate" in ASCII.
const POSTGRES_KEY: i64 = 0x006d_6967_7261_7465;

/// MySQL's locks belong to the whole server, so the name says which database it is for.
const MYSQL_NAME: &str = "CONCAT('componentor-migrate-', LEFT(SHA2(DATABASE(), 256), 40))";

/// How long MySQL waits before we ask again. Some servers refuse to wait forever.
const MYSQL_WAIT_SECONDS: u32 = 3600;

/// Connect for the first time.
///
/// The first connection to a new SQLite file changes how it is written, and SQLite refuses the
/// connections that others open in that moment instead of letting them wait. So they wait here.
pub(crate) async fn open(db: &Connection) -> laravel::Result<()> {
    const SQLITE_BUSY: &str = "5";
    let mut tries = 0;
    loop {
        let opened = db.query("SELECT 1").use_write_connection().scalar::<i64>().await;
        let Err(error) = opened else {
            return Ok(());
        };
        let code = error
            .downcast_ref::<DatabaseError>()
            .and_then(DatabaseError::as_server_error)
            .and_then(|server| server.code.as_deref());
        tries += 1;
        if db.driver() != Driver::Sqlite || code != Some(SQLITE_BUSY) || tries == 100 {
            return Err(error);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[derive(Debug)]
pub(crate) enum Lock {
    Postgres(Transaction<'static>),
    MySql(Transaction<'static>),
    Sqlite(File),
    /// Nobody else can use this database, such as a SQLite database in memory. Or nobody can tell, because its disk
    /// has no locks.
    Alone,
}

impl Lock {
    /// Take the lock. If another program has it, call `waiting` and wait.
    pub async fn take(db: &Connection, waiting: impl FnOnce()) -> laravel::Result<Self> {
        let lock = Self::ask(db, Some(waiting)).await?;
        lock.ok_or_else(|| laravel::Error::msg("couldn't wait for the lock on the database"))
    }

    /// Take the lock, or return `None` if another program has it.
    pub async fn try_take(db: &Connection) -> laravel::Result<Option<Self>> {
        Self::ask(db, None::<fn()>).await
    }

    /// Without `waiting`, it doesn't wait.
    async fn ask(db: &Connection, waiting: Option<impl FnOnce()>) -> laravel::Result<Option<Self>> {
        if db.driver() != Driver::Sqlite && db.configuration().max_connections < 2 {
            return Err(laravel::Error::msg(
                "migrating needs two database connections, one of them for the lock. Set DB_MAX_CONNECTIONS to 2 or more",
            ));
        }
        let lock = match db.driver() {
            Driver::Postgres => Self::postgres(db, waiting).await,
            Driver::MySql | Driver::MariaDb => Self::mysql(db, waiting).await,
            Driver::Sqlite => Self::sqlite(db, waiting).await,
        };
        lock.context("couldn't lock the database for migrating")
    }

    async fn postgres(db: &Connection, waiting: Option<impl FnOnce()>) -> laravel::Result<Option<Self>> {
        // The lock lasts as long as this transaction, which works behind a connection pooler too.
        let mut tx = db.begin().await?;
        for setting in [
            "SET LOCAL idle_in_transaction_session_timeout = 0",
            "SET LOCAL statement_timeout = 0",
            "SET LOCAL lock_timeout = 0",
        ] {
            tx.query(setting).statement().await?;
        }
        let taken = tx
            .query("SELECT pg_try_advisory_xact_lock($1)")
            .bind(POSTGRES_KEY)
            .scalar::<bool>()
            .await?;
        if taken != Some(true) {
            let Some(waiting) = waiting else {
                tx.rollback().await?;
                return Ok(None);
            };
            waiting();
            tx.query("SELECT 1 FROM (SELECT pg_advisory_xact_lock($1)) AS taken")
                .bind(POSTGRES_KEY)
                .select()
                .await?;
        }
        Ok(Some(Self::Postgres(tx)))
    }

    async fn mysql(db: &Connection, mut waiting: Option<impl FnOnce()>) -> laravel::Result<Option<Self>> {
        let mut tx = db.begin().await?;
        let mut seconds = 0;
        loop {
            let taken = tx
                .query(laravel::db::AssertSqlSafe(format!(
                    "SELECT GET_LOCK({MYSQL_NAME}, {seconds})"
                )))
                .scalar::<i64>()
                .await?;
            match taken {
                Some(1) => return Ok(Some(Self::MySql(tx))),
                Some(_) => {}
                None => return Err(laravel::Error::msg("the database server couldn't give the lock")),
            }
            match waiting.take() {
                Some(waiting) => waiting(),
                None if seconds == 0 => {
                    tx.rollback().await?;
                    return Ok(None);
                }
                None => {}
            }
            seconds = MYSQL_WAIT_SECONDS;
        }
    }

    async fn sqlite(db: &Connection, waiting: Option<impl FnOnce()>) -> laravel::Result<Option<Self>> {
        open(db).await?;
        let path = db
            .query("SELECT file FROM pragma_database_list WHERE name = 'main'")
            .scalar::<String>()
            .await?
            .unwrap_or_default();
        if path.is_empty() {
            return Ok(Some(Self::Alone));
        }
        // The file stays: if one program removed it while another waits for it, both could go on.
        let path = PathBuf::from(format!("{path}.migrating"));
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)
            .with_context(|| format!("couldn't open `{}`", path.display()))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Self::Sqlite(file))),
            Err(TryLockError::WouldBlock) => {
                let Some(waiting) = waiting else {
                    return Ok(None);
                };
                waiting();
                let file = tokio::task::spawn_blocking(move || file.lock().map(|()| file)).await??;
                Ok(Some(Self::Sqlite(file)))
            }
            // Mostly a shared disk. Without this, nothing could ever be migrated or restored there.
            Err(TryLockError::Error(error)) => {
                tracing::warn!(
                    %error,
                    "This disk can't lock files, so make sure that only one program migrates the database"
                );
                Ok(Some(Self::Alone))
            }
        }
    }

    /// Fail if the connection that has the lock is lost, because another program may have it by now.
    pub async fn check(&mut self) -> laravel::Result<()> {
        let held = match self {
            Self::Postgres(tx) => tx.query("SELECT 1").scalar::<i64>().await.map(|_| true),
            Self::MySql(tx) => tx
                .query(laravel::db::AssertSqlSafe(format!(
                    "SELECT COALESCE(IS_USED_LOCK({MYSQL_NAME}) = CONNECTION_ID(), 0)"
                )))
                .scalar::<i64>()
                .await
                .map(|held| held == Some(1)),
            Self::Sqlite(_) | Self::Alone => Ok(true),
        };
        match held {
            Ok(true) => Ok(()),
            Ok(false) => Err(laravel::Error::msg("the lock on the database was lost")),
            Err(error) => Err(error.context("the lock on the database was lost")),
        }
    }

    pub async fn release(self) -> laravel::Result<()> {
        match self {
            Self::Postgres(tx) => tx.rollback().await,
            Self::MySql(mut tx) => {
                // It belongs to the connection, which goes back to the pool.
                tx.query(laravel::db::AssertSqlSafe(format!("DO RELEASE_LOCK({MYSQL_NAME})")))
                    .statement()
                    .await?;
                tx.rollback().await
            }
            Self::Sqlite(file) => Ok(file.unlock()?),
            Self::Alone => Ok(()),
        }
    }
}
