//! Laravel's `migrate:fresh` and its test databases run Laravel's own migrations. This is the only
//! one, and it runs ours, which are listed in the folder above.
use laravel::db::Connection;

pub async fn migrate(db: &Connection) -> laravel::Result<()> {
    componentor_migrations::run(db).await
}
