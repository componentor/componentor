//! Accepting the terms of service (record 0003, build step 11). The privacy policy isn't accepted: it only
//! tells people what we do.

use laravel::config::config;
use laravel::db::{self, Builder, col, values};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::legal::Edition;
use crate::session::now;

/// Terms that someone accepted.
#[derive(Debug, Clone, Serialize, db::FromRow)]
pub struct Accepted {
    pub version: String,
    pub accepted_at: Timestamp,
}

impl Accepted {
    /// Whether these are the terms that apply now.
    #[must_use]
    pub fn is_current(&self) -> bool {
        self.version == Edition::now(&config()).version()
    }
}

/// Note that a new person accepts the terms as they are now. It belongs in the transaction that makes the
/// person.
pub(crate) async fn accept(person: Uuid) -> laravel::Result<()> {
    db::table("accepted_terms")
        .insert(values! { person_id: person, version: Edition::now(&config()).version(), accepted_at: now() })
        .await?;
    Ok(())
}

/// What a person has accepted, newest first.
pub async fn accepted(person: Uuid) -> laravel::Result<Vec<Accepted>> {
    of(person)
        .use_write_connection()
        .select(["version", "accepted_at"])
        .order_by(col("accepted_at").desc())
        .get()
        .await
}

/// Everything here of a person whose account is being deleted.
pub async fn delete(person: Uuid) -> laravel::Result<()> {
    of(person).delete().await?;
    Ok(())
}

fn of(person: Uuid) -> Builder {
    db::table("accepted_terms").filter(col("person_id").eq(person))
}
